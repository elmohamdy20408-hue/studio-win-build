#!/usr/bin/env python3
"""
Elmohamdy Studio - template engine (reference renderer)
=======================================================
Renders a template pack entry onto a clip. Every template is a folder with a
template.json (name, description, parameters, layers, timing) plus optional
assets. The program calls this the same way the CLI does:

    python3 emrender.py render --template pack/<id> --input clip.mp4 \
        --output out.mp4 --params my_values.json --start 0 --duration 4

The engine is ffmpeg + Pillow only, so the Windows build can ship it as is.
"""
import argparse
import json
import math
import os
import shutil
import subprocess
import sys

def tone(brightness=0.0, saturation=1.0, contrast=1.0):
    """The look `eq` gives, without `eq`.

    The FFmpeg the program links is an LGPL build and carries no `eq` filter
    (it is GPL-only), so a graph that names it dies with "No such filter".
    Brightness and contrast become one curves table in the 0..1 scale curves
    wants, and saturation the hue filter's own.
    """
    parts = []
    if abs(contrast - 1.0) > 1e-6 or abs(brightness) > 1e-6:
        points = []
        for step in (0, 32, 64, 96, 128, 160, 192, 224, 255):
            x = step / 255.0
            y = (x - 0.5) * contrast + 0.5 + brightness
            points.append(f"{x:.3f}/{max(0.0, min(1.0, y)):.3f}")
        parts.append("curves=all='" + " ".join(points) + "'")
    if abs(saturation - 1.0) > 1e-6:
        parts.append(f"hue=s={saturation:.3f}")
    return ",".join(parts)


# A Windows console is cp1252 unless something says otherwise, and the pack
# speaks Arabic: printing a template name to it would raise and take the whole
# run down. Say UTF-8 and never let a console's code page decide whether the
# render happens.
for _stream in (sys.stdout, sys.stderr):
    try:
        _stream.reconfigure(encoding="utf-8", errors="replace")
    except (AttributeError, ValueError):
        pass
import tempfile

from PIL import Image, ImageDraw, ImageFilter, ImageFont

# Python 3.11's -I implies -P, which keeps this folder off sys.path; the
# extra renderers live beside this file, so put it back.
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
# Run as a program this file is `__main__`, and `import emrender` inside
# emrender_extra would load it a second time with a second set of globals:
# the recorded Arabic lines would go to one and be read from the other.
sys.modules.setdefault("emrender", sys.modules["__main__"])


def _find_program(name):
    """The ffmpeg beside the app first, then PATH.

    The program ships its own FFmpeg libraries and, from this build on, its
    ffmpeg.exe and ffprobe.exe beside concat.exe; emrender.py sits at
    <app>/resources/studio/tools/emrender, four folders under the app.
    """
    exe = name + (".exe" if os.name == "nt" else "")
    here = os.path.dirname(os.path.abspath(__file__))
    for base in (os.environ.get("CONCAT_FFMPEG_DIR", ""),
                 os.path.dirname(os.path.abspath(sys.executable)),
                 os.path.abspath(os.path.join(here, *[os.pardir] * 4))):
        if not base:
            continue
        candidate = os.path.join(base, exe)
        if os.path.isfile(candidate):
            return candidate
    found = shutil.which(exe) or shutil.which(name)
    return found or name


FFMPEG = _find_program("ffmpeg")
FFPROBE = _find_program("ffprobe")

_ENCODER = None


def _encodes_with(args):
    cmd = [FFMPEG, "-v", "error", "-f", "lavfi", "-i", "color=c=black:s=64x64:d=0.2",
           "-frames:v", "1"] + args + ["-f", "null", "-"]
    try:
        return subprocess.run(cmd, capture_output=True).returncode == 0
    except OSError:
        return False


def video_encoder():
    """The best H.264 this FFmpeg has, proved by encoding one frame.

    The app ships an LGPL FFmpeg, which has no libx264; Media Foundation's
    h264_mf is there on Windows and absent elsewhere. Never assume: encode a
    frame with each and take the first that works.
    """
    global _ENCODER
    if _ENCODER is not None:
        return _ENCODER
    for args in (["-c:v", "libx264", "-preset", "veryfast"],
                 ["-c:v", "h264_mf", "-b:v", "6M"],
                 ["-c:v", "libopenh264", "-b:v", "6M"],
                 ["-c:v", "mpeg4", "-q:v", "2"]):
        if _encodes_with(args):
            _ENCODER = args
            return args
    _ENCODER = ["-c:v", "mpeg4", "-q:v", "2"]
    return _ENCODER

HERE = os.path.dirname(os.path.abspath(__file__))
FONTS = os.path.join(HERE, "fonts")

# ---------------------------------------------------------------- Arabic text
# Pillow's Windows wheels ship without libraqm: direction="rtl" raises there,
# and Arabic drawn without it comes out with its letters apart. So every
# Arabic string is recorded instead of drawn, and burned in afterwards by
# FFmpeg's libass, which shapes with harfbuzz and fribidi and reads the pack's
# own fonts. Latin text still goes through Pillow.
import re as _re

_ASS_LINES = []
_ASS_FPS = 30.0
_ASS_FRAME = 0
_ASS_NOW = 0.0
# Text drawn into a smaller image (a card) is recorded in that image's
# coordinates; the renderer sets where that image lands in the frame.
_ASS_OFFSET = (0.0, 0.0)
_ARABIC = _re.compile("[\u0600-\u06FF\u0750-\u077F\u08A0-\u08FF\uFB50-\uFDFF\uFE70-\uFEFF]")


def _arabic(text):
    return bool(isinstance(text, str) and _ARABIC.search(text))


def _ass_align(anchor):
    """PIL's two-letter anchor as ASS's numpad alignment."""
    a = (anchor or "la").lower()
    if len(a) < 2:
        return 7
    column = {"l": 0, "m": 1, "r": 2, "s": 0}.get(a[0], 0)
    row = {"a": 0, "m": 1, "s": 2, "d": 2}.get(a[1], 0)
    return 7 - 3 * row + column


def _ass_colour(fill):
    from PIL import ImageColor
    try:
        if isinstance(fill, str):
            r, g, b = ImageColor.getrgb(fill)[:3]
        elif isinstance(fill, (tuple, list)) and len(fill) >= 3:
            r, g, b = fill[:3]
        else:
            r, g, b = 255, 255, 255
    except Exception:
        r, g, b = 255, 255, 255
    return "&H%02X%02X%02X&" % (int(b), int(g), int(r))


def _ass_family(font):
    """The family name libass matches on, not the file's name.

    Almarai-Bold.ttf is family "Almarai", style "Bold": asking libass for
    "Almarai-Bold" makes it fall back to a font with no Arabic at all.
    """
    try:
        family, style = font.getname()
        return family + ("\\b1" if "bold" in (style or "").lower() else "")
    except Exception:
        return os.path.splitext(os.path.basename(getattr(font, "path", "") or ""))[0]


def _record(xy, text, font, fill, anchor):
    align = _ass_align(anchor)
    x = float(xy[0]) + _ASS_OFFSET[0]
    y = float(xy[1]) + _ASS_OFFSET[1]
    size = float(getattr(font, "size", 48) or 48)
    # Pillow's "a" anchor is the ascender's top; libass's top alignment is the
    # top of a line box that carries leading above it. Lift it by the gap.
    if align in (7, 8, 9):
        y -= 0.12 * size
    _ASS_LINES.append({
        "text": text,
        "x": x, "y": y,
        "size": size,
        "colour": _ass_colour(fill),
        "align": align,
        "font": _ass_family(font),
        "t": _ASS_NOW,
    })


_orig_text = ImageDraw.ImageDraw.text
_orig_bbox = ImageDraw.ImageDraw.textbbox
_orig_length = ImageDraw.ImageDraw.textlength


def _text(self, xy, text, *a, **kw):
    if _arabic(text):
        _record(xy, text, kw.get("font", a[1] if len(a) > 1 else None),
                kw.get("fill", a[0] if a else None), kw.get("anchor"))
        return
    kw.pop("direction", None)
    kw.pop("language", None)
    return _orig_text(self, xy, text, *a, **kw)


def _bbox(self, xy, text, *a, **kw):
    kw.pop("direction", None)
    kw.pop("language", None)
    return _orig_bbox(self, xy, text, *a, **kw)


def _length(self, text, *a, **kw):
    kw.pop("direction", None)
    kw.pop("language", None)
    return _orig_length(self, text, *a, **kw)


_orig_save = Image.Image.save


def _save(self, fp, *a, **kw):
    global _ASS_FRAME, _ASS_NOW
    result = _orig_save(self, fp, *a, **kw)
    if isinstance(fp, str) and fp.lower().endswith(".png"):
        _ASS_FRAME += 1
        _ASS_NOW = _ASS_FRAME / _ASS_FPS if _ASS_FPS else 0.0
    return result


if not getattr(Image.Image, "_elm_arabic", False):
    Image.Image._elm_arabic = True
    Image.Image.save = _save

if not getattr(ImageDraw.ImageDraw, "_elm_arabic", False):
    ImageDraw.ImageDraw._elm_arabic = True
    ImageDraw.ImageDraw.text = _text
    ImageDraw.ImageDraw.textbbox = _bbox
    ImageDraw.ImageDraw.textlength = _length


def _ass_time(seconds):
    seconds = max(0.0, float(seconds))
    h = int(seconds // 3600)
    m = int((seconds % 3600) // 60)
    return "%d:%02d:%05.2f" % (h, m, seconds % 60)


def _burn_arabic(path, w, h, fps, duration):
    """One libass pass over the finished render, in a scratch folder.

    The .ass is written there and named relatively, so no drive letter or
    space ever reaches ffmpeg's filter parser.
    """
    if not _ASS_LINES:
        return
    work = tempfile.mkdtemp(prefix="ass-")
    try:
        head = (
            "[Script Info]\nScriptType: v4.00+\nPlayResX: %d\nPlayResY: %d\n"
            "WrapStyle: 2\nScaledBorderAndShadow: yes\n\n"
            "[V4+ Styles]\n"
            "Format: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, "
            "OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, "
            "ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, "
            "MarginL, MarginR, MarginV, Encoding\n"
            "Style: Main,Almarai,48,&H00FFFFFF,&H00FFFFFF,&H00000000,&H00000000,"
            "0,0,0,0,100,100,0,0,1,0,0,5,0,0,0,1\n\n"
            "[Events]\n"
            "Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, "
            "Effect, Text\n" % (w, h)
        )
        groups = {}
        for line in _ASS_LINES:
            key = (line["text"], round(line["size"], 1), line["colour"],
                   line["align"], line["font"])
            point = (line["x"], line["y"])
            seen = groups.get(key)
            if seen is None:
                groups[key] = {"t0": line["t"], "t1": line["t"],
                               "p0": point, "p1": point}
            else:
                if line["t"] < seen["t0"]:
                    seen["t0"], seen["p0"] = line["t"], point
                if line["t"] >= seen["t1"]:
                    seen["t1"], seen["p1"] = line["t"], point
        body = []
        for (text, size, colour, align, face), g in groups.items():
            tags = "\\an%d\\fs%.1f\\c%s" % (align, size, colour)
            moved = (round(g["p0"][0], 1), round(g["p0"][1], 1)) != (
                round(g["p1"][0], 1), round(g["p1"][1], 1))
            if moved and g["t1"] > g["t0"]:
                # It travelled while it was on screen: say where from and to,
                # instead of drawing every step of the way at once.
                tags += "\\move(%.1f,%.1f,%.1f,%.1f,%d,%d)" % (
                    g["p0"][0], g["p0"][1], g["p1"][0], g["p1"][1],
                    int(g["t0"] * 1000), int(g["t1"] * 1000))
            else:
                tags += "\\pos(%.1f,%.1f)" % (g["p1"][0], g["p1"][1])
            if face:
                name, _, bold = face.partition("\\b1")
                tags += "\\fn" + name + ("\\b1" if bold else "")
            # Drawn on one frame only (a card, a logo) means "for the whole
            # clip"; drawn over a span means "from its first frame to its last".
            start_t = g["t0"]
            end_t = (min(float(duration), g["t1"] + 1.0 / (fps or 30))
                     if g["t1"] > g["t0"] else float(duration))
            body.append("Dialogue: 0,%s,%s,Main,,0,0,0,,{%s}%s" % (
                _ass_time(start_t), _ass_time(end_t), tags,
                text.replace("\n", "\\N")))
        with open(os.path.join(work, "subs.ass"), "w", encoding="utf-8") as f:
            f.write(head + "\n".join(body) + "\n")
        # relpath across two drives raises on Windows, and the runner's temp
        # folder and its workspace are on different drives: carry the fonts.
        shutil.copytree(FONTS, os.path.join(work, "fonts"))
        fonts = "fonts"
        # libass asks fontconfig, and fontconfig answers with whatever the
        # machine has - DejaVu, which has no Arabic. A fontconfig that knows
        # only the pack's own fonts makes the answer the right one, on any
        # machine, every time.
        cache = os.path.join(work, "fc-cache")
        os.makedirs(cache, exist_ok=True)
        conf = os.path.join(work, "fonts.conf")
        with open(conf, "w", encoding="utf-8") as f:
            f.write(
                '<?xml version="1.0"?>\n<!DOCTYPE fontconfig SYSTEM "fonts.dtd">\n'
                "<fontconfig>\n  <dir>%s</dir>\n  <cachedir>%s</cachedir>\n</fontconfig>\n"
                % (os.path.join(work, "fonts").replace("\\", "/"),
                   cache.replace("\\", "/")))
        env = dict(os.environ)
        env["FONTCONFIG_FILE"] = conf
        env["FONTCONFIG_PATH"] = work
        out2 = os.path.join(work, "out.mp4")
        cmd = [FFMPEG, "-v", "error", "-y", "-i", os.path.abspath(path),
               "-vf", "ass=subs.ass:fontsdir=%s" % fonts,
               "-c:a", "copy"] + encode_args(w, h, fps) + [out2]
        done = subprocess.run(cmd, cwd=work, capture_output=True, text=True, env=env)
        if done.returncode != 0:
            sys.stderr.write("libass pass failed: %s\n%s\n" % (" ".join(cmd), done.stderr[-3000:]))
            raise SystemExit("libass pass failed")
        shutil.move(out2, path)
    finally:
        shutil.rmtree(work, ignore_errors=True)

FONT_FILES = {
    "Almarai": "Almarai-Bold.ttf",
    "Tajawal": "Tajawal-Bold.ttf",
    "Tajawal-Regular": "Tajawal-Regular.ttf",
    "Cairo": "Cairo.ttf",
    "Bebas Neue": "BebasNeue-Regular.ttf",
    "Montserrat": "Montserrat.ttf",
    "Playfair Display": "PlayfairDisplay.ttf",
}

# ---------------------------------------------------------------- utilities


def rgba(value, default=(255, 255, 255, 255)):
    if value is None:
        return default
    if isinstance(value, (list, tuple)):
        v = list(value) + [255] * (4 - len(value))
        return tuple(int(x) for x in v[:4])
    s = str(value).strip().lstrip("#")
    if len(s) == 6:
        s += "ff"
    if len(s) == 8:
        return tuple(int(s[i:i + 2], 16) for i in (0, 2, 4, 6))
    return default


def ease(t, kind="outExpo"):
    t = max(0.0, min(1.0, t))
    if kind == "linear":
        return t
    if kind == "outCubic":
        return 1 - (1 - t) ** 3
    if kind == "inOutCubic":
        return 4 * t ** 3 if t < 0.5 else 1 - (-2 * t + 2) ** 3 / 2
    if kind == "outQuint":
        return 1 - (1 - t) ** 5
    if kind == "inOutSine":
        return -(math.cos(math.pi * t) - 1) / 2
    # outExpo
    return 1.0 if t >= 1 else 1 - 2 ** (-10 * t)


def font(family, size, weight=None):
    path = os.path.join(FONTS, FONT_FILES.get(family, family))
    f = ImageFont.truetype(path, size)
    if weight:
        try:
            f.set_variation_by_name(weight)
        except Exception:
            try:
                f.set_variation_by_axes([weight])
            except Exception:
                pass
    return f


def measure(draw, text, f, direction=None, language=None, tracking=0):
    if not text:
        return 0, 0
    if tracking:
        return latin_width(f, text, tracking), f.size
    box = draw.textbbox((0, 0), text, font=f, direction=direction, language=language)
    return box[2] - box[0], box[3] - box[1]


def latin_width(f, text, tracking):
    return sum(f.getlength(c) for c in text) + tracking * max(0, len(text) - 1)


def draw_latin_tracked(draw, xy, text, f, fill, tracking, anchor="mm"):
    x, y = xy
    total = latin_width(f, text, tracking)
    if anchor == "mm":
        x -= total / 2
    for c in text:
        draw.text((x, y), c, font=f, fill=fill, anchor="lm")
        x += f.getlength(c) + tracking


def text_with_backing(size, boxes, color, radius=28, pad=44, opacity=0.55, blur=26):
    pad = pad
    """Soft dark plate behind text, so type never merges with the footage."""
    layer = Image.new("RGBA", size, (0, 0, 0, 0))
    d = ImageDraw.Draw(layer)
    for (x0, y0, x1, y1) in boxes:
        d.rounded_rectangle(
            [x0 - pad, y0 - pad * 0.55, x1 + pad, y1 + pad * 0.55],
            radius=radius, fill=rgba(color)[:3] + (int(255 * opacity),),
        )
    layer = layer.filter(ImageFilter.GaussianBlur(blur))
    return layer


def rounded_mask(size, box, radius):
    m = Image.new("L", size, 0)
    ImageDraw.Draw(m).rounded_rectangle(box, radius=radius, fill=255)
    return m


def cover_crop(im, w, h, focus_x=0.5, focus_y=0.5, zoom=1.0):
    sw, sh = im.size
    scale = max(w / sw, h / sh) * zoom
    nw, nh = max(w, int(sw * scale + 0.5)), max(h, int(sh * scale + 0.5))
    im = im.resize((nw, nh), Image.LANCZOS)
    x = int((nw - w) * focus_x)
    y = int((nh - h) * focus_y)
    return im.crop((x, y, x + w, y + h))


def vignette(size, strength):
    if strength <= 0:
        return None
    w, h = size
    small = Image.new("L", (64, 114), 0)
    d = ImageDraw.Draw(small)
    for i in range(60):
        a = int(255 * strength * (i / 60.0) ** 2.2)
        d.ellipse([-30 + i, -30 + i, 94 - i, 144 - i], outline=a, width=2)
    small = small.filter(ImageFilter.GaussianBlur(6)).resize((w, h), Image.BICUBIC)
    layer = Image.new("RGBA", size, (0, 0, 0, 0))
    layer.putalpha(small)
    return layer


def probe(path):
    out = subprocess.run(
        [FFPROBE, "-v", "error", "-select_streams", "v:0",
         "-show_entries", "stream=width,height,r_frame_rate:format=duration",
         "-of", "json", path],
        capture_output=True, text=True, check=True).stdout
    j = json.loads(out)
    st = j["streams"][0]
    num, den = (st.get("r_frame_rate") or "30/1").split("/")
    return {
        "w": int(st["width"]), "h": int(st["height"]),
        "fps": float(num) / float(den or 1),
        "duration": float(j.get("format", {}).get("duration") or 0.0),
    }


def run(cmd):
    p = subprocess.run(cmd, capture_output=True, text=True)
    if p.returncode != 0:
        sys.stderr.write(" ".join(cmd) + "\n" + p.stderr[-4000:] + "\n")
        raise SystemExit("ffmpeg failed")


def fit_font(family, size, text, max_w):
    """The font at `size`, shrunk until `text` fits `max_w`.

    A template that draws a name has to fit the frame: the size a person
    picks is the size they want, until it would run off the edge.
    """
    face = font(family, size)
    if max_w <= 0 or not text:
        return face
    width = face.getlength(text)
    if width <= max_w:
        return face
    return font(family, max(8, int(size * max_w / width)))


def encode_args(out_w, out_h, fps, crf=18):
    enc = list(video_encoder())
    if enc[1] == "libx264":
        enc += ["-crf", str(crf)]
    return enc + ["-pix_fmt", "yuv420p", "-r", str(fps), "-movflags", "+faststart"]


# ---------------------------------------------------------------- templates


def render_golden_frame(tpl, p, src, dst, start, duration, out_w, out_h, fps, crf):
    """Landscape / off-ratio clip inside a vertical frame: blurred self behind,
    sharp clip inside a gold border."""
    info = probe(src)
    k = out_w / 1080.0
    inset = float(p["frame_inset"]) * k
    frame_w = float(p["frame_width"]) * k
    radius = float(p["corner_radius"]) * k
    # the sharp window is a fixed portrait-ish aspect cut out of the source, so a
    # 16:9 clip fills the frame instead of sitting in it as a thin strip
    win_aspect = float(p.get("clip_aspect") or 0.8)
    clip_w = out_w - 2 * inset
    clip_h = clip_w / win_aspect
    max_h = out_h * float(p.get("clip_height_ratio") or 0.65)
    if clip_h > max_h:
        clip_h = max_h
        clip_w = clip_h * win_aspect
    cx = out_w / 2.0
    cy = out_h * float(p["pos_y"])

    # where to cut the sharp window out of the source: geometric centre, or the
    # densest vertical band of the picture (the person), so a body standing to
    # one side is not sliced off
    crop_x = 0.5
    if p.get("auto_center", True) and info["w"] > 1:
        try:
            probe_png = tempfile.mktemp(suffix=".png")
            subprocess.run([FFMPEG, "-v", "error", "-y", "-ss", str(start + min(0.5, duration / 3)),
                            "-i", src, "-frames:v", "1", probe_png], check=True)
            g = Image.open(probe_png).convert("L")
            g = g.resize((240, max(1, int(240 * g.height / g.width))))
            edges = g.filter(ImageFilter.FIND_EDGES)
            cols = [0.0] * 240
            px = edges.load()
            for y in range(edges.height):
                for x in range(240):
                    cols[x] += px[x, y]
            win = max(8, int(240 * min(1.0, (clip_w / clip_h) / (info["w"] / float(info["h"])))))
            best, best_i, acc = -1.0, 0, sum(cols[:win])
            for i in range(1, 240 - win + 1):
                acc += cols[i + win - 1] - cols[i - 1]
                if acc > best:
                    best, best_i = acc, i
            crop_x = min(1.0, max(0.0, (best_i + win / 2.0) / 240.0))
            os.unlink(probe_png)
        except Exception:
            crop_x = 0.5
    p = dict(p)
    p["_crop_x"] = crop_x
    x0, y0 = cx - clip_w / 2.0, cy - clip_h / 2.0
    x1, y1 = x0 + clip_w, y0 + clip_h
    gold = rgba(p["frame_color"])
    inner = rgba(p.get("inner_line_color") or "#F6EEDC")

    tmp = tempfile.mkdtemp(prefix="gf_")
    try:
        # 1. frame + glow + hairline
        ov = Image.new("RGBA", (out_w, out_h), (0, 0, 0, 0))
        glow = float(p.get("glow") or 0)
        if glow > 0:
            g = Image.new("RGBA", (out_w, out_h), (0, 0, 0, 0))
            ImageDraw.Draw(g).rounded_rectangle(
                [x0, y0, x1, y1], radius=radius,
                outline=gold[:3] + (int(150 * glow),), width=max(1, int(frame_w * 2.2)))
            ov = Image.alpha_composite(ov, g.filter(ImageFilter.GaussianBlur(18 * k)))
        ImageDraw.Draw(ov).rounded_rectangle(
            [x0, y0, x1, y1], radius=radius, outline=gold, width=max(1, int(frame_w)))
        if p.get("inner_line", True):
            i = float(p.get("inner_line_gap") or 12) * k
            ImageDraw.Draw(ov).rounded_rectangle(
                [x0 + i, y0 + i, x1 - i, y1 - i], radius=max(2, radius - 6),
                outline=inner[:3] + (110,), width=1)
        ov_path = os.path.join(tmp, "frame.png")
        ov.save(ov_path)

        # 2. rounded mask for the sharp clip
        mask = rounded_mask((out_w, out_h), [x0, y0, x1, y1], radius)
        mask_path = os.path.join(tmp, "mask.png")
        mask.save(mask_path)

        # 3. vignette
        vig = vignette((out_w, out_h), float(p.get("vignette") or 0))
        vig_path = os.path.join(tmp, "vig.png")
        (vig or Image.new("RGBA", (out_w, out_h), (0, 0, 0, 0))).save(vig_path)

        dim = float(p.get("dim") or 0)
        blur = float(p.get("blur_sigma") or 40)
        sat = float(p.get("bg_saturation") or 1.05)
        bw, bh = max(16, int(out_w / 4)), max(16, int(out_h / 4))
        fc = (
            f"[0:v]scale={out_w}:{out_h}:force_original_aspect_ratio=increase,"
            f"crop={out_w}:{out_h},scale={bw}:{bh},gblur=sigma={blur / 4:.2f},"
            f"scale={out_w}:{out_h}:flags=bicubic,"
            + tone(brightness=-0.55 * dim / 2.0, saturation=sat)
            + (f",noise=alls={int(float(p.get('grain') or 0))}:allf=t+u" if float(p.get('grain') or 0) > 0 else "")
            + f",format=rgba[bg];"
            f"[0:v]scale={int(clip_w)}:{int(clip_h)}:force_original_aspect_ratio=increase,"
            f"crop={int(clip_w)}:{int(clip_h)}:(iw-{int(clip_w)})*{crop_x:.4f}:(ih-{int(clip_h)})*0.5,format=rgba,"
            f"pad={out_w}:{out_h}:{int(x0)}:{int(y0)}:color=black@0[fg];"
            f"[fg][2:v]alphamerge[fgm];"
            f"[bg][fgm]overlay=0:0:shortest=1[base];"
            f"[base][1:v]overlay=0:0:shortest=1[b2];"
            f"[b2][3:v]overlay=0:0:shortest=1,format=yuv420p[v]"
        )
        cmd = [FFMPEG, "-v", "error", "-y",
               "-ss", str(start), "-t", str(duration), "-i", src,
               "-loop", "1", "-i", ov_path,
               "-loop", "1", "-i", mask_path,
               "-loop", "1", "-i", vig_path,
               "-filter_complex", fc, "-map", "[v]", "-an", "-t", str(duration),
               *encode_args(out_w, out_h, fps, crf), dst]
        run(cmd)
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


def _card_geometry(p, out_w, out_h):
    cw = float(p["card_width"])
    ch = float(p["card_height"])
    cx = out_w / 2.0
    cy = out_h * float(p["pos_y"])
    return cw, ch, cx, cy


def _card_base(p, out_w, out_h, t, tpl_dur):
    """Returns (rgba layer, progress info) for time t (seconds)."""
    in_s = float(p["in_ms"]) / 1000.0
    out_s = float(p["out_ms"]) / 1000.0
    ease_kind = p.get("ease", "outExpo")
    a_in = ease(t / in_s, ease_kind) if in_s > 0 else 1.0
    a_out = 1.0
    if tpl_dur > out_s:
        a_out = 1 - ease((t - (tpl_dur - out_s)) / out_s, "inOutCubic")
    alpha = max(0.0, min(a_in, a_out))
    return alpha, a_in


def render_character_card(tpl, p, src, dst, start, duration, out_w, out_h, fps, crf):
    """Round photo + Arabic name + Latin name + line under it, over the footage."""
    k = out_w / 1080.0
    pp = dict(p)
    for key in ("card_width", "card_height", "circle_size", "ring_width", "size_name_ar",
                "size_name_en", "size_title_ar", "panel_radius"):
        pp[key] = float(p.get(key)) * k
    for key in ("focus_x", "focus_y", "zoom", "panel_alpha", "pos_y"):
        pp[key] = p.get(key)
    cw, ch, cx, cy = _card_geometry(pp, out_w, out_h)
    gold = rgba(p["accent"])
    cream = rgba(p.get("text_color") or "#F5EFE3")
    muted = rgba(p.get("muted_color") or "#C9BFAC")
    panel = rgba(p.get("panel_color") or "#100E0B", (16, 14, 11, 255))
    d_size = float(pp["circle_size"])
    f_name = font(p.get("font_ar", "Almarai"), int(pp["size_name_ar"]))
    f_en = font(p.get("font_en", "Bebas Neue"), int(pp["size_name_en"]))
    f_title = font(p.get("font_title", "Tajawal-Regular"), int(pp["size_title_ar"]))
    photo = Image.open(p["photo"]).convert("RGB")

    pad_l = 44 * k
    circ_x0 = cx - cw / 2 + pad_l
    circ_cy = cy
    text_right = cx + cw / 2 - pad_l
    text_left = circ_x0 + d_size + 34

    total_frames = max(1, int(round(duration * fps)))
    tmp = tempfile.mkdtemp(prefix="cc_")
    try:
        # static pieces rendered once
        for i in range(total_frames):
            t = i / fps
            alpha, a_in = _card_base(p, out_w, out_h, t, duration)
            if alpha <= 0.001:
                Image.new("RGBA", (out_w, out_h), (0, 0, 0, 0)).save(
                    os.path.join(tmp, "%05d.png" % i))
                continue
            layer = Image.new("RGBA", (out_w, out_h), (0, 0, 0, 0))
            dy = (1 - a_in) * 70

            # shadow + panel
            sh = Image.new("RGBA", (out_w, out_h), (0, 0, 0, 0))
            ImageDraw.Draw(sh).rounded_rectangle(
                [cx - cw / 2 + 6, cy - ch / 2 + dy + 18, cx + cw / 2 + 6, cy + ch / 2 + dy + 18],
                radius=float(pp.get("panel_radius", 26)), fill=(0, 0, 0, 150))
            layer = Image.alpha_composite(layer, sh.filter(ImageFilter.GaussianBlur(26 * k)))

            pan = Image.new("RGBA", (out_w, out_h), (0, 0, 0, 0))
            pd = ImageDraw.Draw(pan)
            box = [cx - cw / 2, cy - ch / 2 + dy, cx + cw / 2, cy + ch / 2 + dy]
            pd.rounded_rectangle(box, radius=float(pp.get("panel_radius", 26)),
                                 fill=panel[:3] + (int(255 * float(p.get("panel_alpha", 0.86))),))
            pd.rounded_rectangle(box, radius=float(pp.get("panel_radius", 26)),
                                 outline=gold[:3] + (int(255 * float(p.get("panel_border_alpha", 0.85))),),
                                 width=max(1, int(float(p.get("panel_border", 1.5)) * k)))
            layer = Image.alpha_composite(layer, pan)

            # photo circle
            scale = 0.86 + 0.14 * a_in
            d_now = d_size * scale
            cxr = circ_x0 + d_size / 2
            cyr = circ_cy + dy
            crop = cover_crop(photo, int(d_now), int(d_now),
                              float(p.get("focus_x", 0.5)), float(p.get("focus_y", 0.42)),
                              float(p.get("zoom", 1.0)))
            cmask = Image.new("L", (int(d_now), int(d_now)), 0)
            ImageDraw.Draw(cmask).ellipse([0, 0, d_now - 1, d_now - 1], fill=255)
            ring = Image.new("RGBA", (out_w, out_h), (0, 0, 0, 0))
            ImageDraw.Draw(ring).ellipse(
                [cxr - d_now / 2 - 7, cyr - d_now / 2 - 7, cxr + d_now / 2 + 7, cyr + d_now / 2 + 7],
                outline=gold, width=max(1, int(pp.get("ring_width", 4))))
            layer = Image.alpha_composite(layer, ring)
            layer.paste(crop, (int(cxr - d_now / 2), int(cyr - d_now / 2)), cmask)

            # text block (right aligned, RTL)
            d = ImageDraw.Draw(layer)
            na = min(1.0, max(0.0, (a_in - 0.25) / 0.6))
            ne = min(1.0, max(0.0, (a_in - 0.45) / 0.6))
            nt = min(1.0, max(0.0, (a_in - 0.6) / 0.5))
            y = cy + dy - ch / 2 + 66 * k
            if p.get("name_ar"):
                d.text((text_right, y), p["name_ar"], font=f_name,
                       fill=cream[:3] + (int(255 * na * alpha),),
                       anchor="ra", direction="rtl", language="ar")
            y += f_name.size * 1.18
            if p.get("name_en"):
                d.text((text_right, y), str(p["name_en"]).upper(), font=f_en,
                       fill=gold[:3] + (int(255 * ne * alpha),),
                       anchor="ra", language="en")
            y += f_en.size * 1.25
            # gold divider grows
            dw = 96 * k * ease(min(1.0, a_in * 1.2), "outCubic")
            if p.get("divider", True):
                d.rounded_rectangle([text_right - dw, y, text_right, y + 3],
                                    radius=2, fill=gold[:3] + (int(230 * nt * alpha),))
            y += 22 * k
            if p.get("title_ar"):
                d.text((text_right, y), p["title_ar"], font=f_title,
                       fill=muted[:3] + (int(255 * nt * alpha),),
                       anchor="ra", direction="rtl", language="ar")
            if p.get("title_en"):
                # The Arabic title needs the same words in Latin, or the card
                # says one thing in one language and nothing in the other.
                d.text((text_right, y + f_title.size * 1.3), str(p["title_en"]).upper(),
                       font=f_title, fill=muted[:3] + (int(200 * nt * alpha),),
                       anchor="ra", language="en")

            if alpha < 0.999:
                a = layer.getchannel("A").point(lambda v: int(v * alpha))
                layer.putalpha(a)
            layer.save(os.path.join(tmp, "%05d.png" % i))

        fc = (f"[0:v]scale={out_w}:{out_h}:force_original_aspect_ratio=increase,"
              f"crop={out_w}:{out_h},format=rgba[bg];"
              f"[bg][1:v]overlay=0:0:shortest=1,format=yuv420p[v]")
        cmd = [FFMPEG, "-v", "error", "-y",
               "-ss", str(start), "-t", str(duration), "-i", src,
               "-framerate", str(fps), "-start_number", "0", "-i", os.path.join(tmp, "%05d.png"),
               "-filter_complex", fc, "-map", "[v]", "-an", "-t", str(duration),
               *encode_args(out_w, out_h, fps, crf), dst]
        run(cmd)
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


def render_bilingual_title(tpl, p, src, dst, start, duration, out_w, out_h, fps, crf):
    """Arabic display line + Latin subline + gold rule, revealed in sequence."""
    k = out_w / 1080.0
    cream = rgba(p.get("text_color") or "#F6F0E4")
    gold = rgba(p["accent"])
    f_ar = fit_font(p.get("font_ar", "Almarai"), int(float(p["size_ar"]) * k),
                    p.get("text_ar", ""), out_w * 0.92)
    f_en = font(p.get("font_en", "Bebas Neue"), int(float(p["size_en"]) * k))
    tracking = float(p.get("tracking_en", 8)) * k
    cy = out_h * float(p["pos_y"])
    in_s = float(p["in_ms"]) / 1000.0
    out_s = float(p["out_ms"]) / 1000.0

    auto_backing = 0.0
    if p.get("auto_backing", True):
        try:
            probe_png = tempfile.mktemp(suffix=".png")
            subprocess.run([FFMPEG, "-v", "error", "-y", "-ss", str(start + min(0.4, duration / 3)),
                            "-i", src, "-frames:v", "1", probe_png], check=True)
            im = Image.open(probe_png).convert("L").resize((out_w, out_h))
            band = im.crop((int(out_w * 0.1), int(cy - out_h * 0.12),
                            int(out_w * 0.9), int(cy + out_h * 0.12)))
            edge = band.filter(ImageFilter.FIND_EDGES)
            busy = sum(edge.getdata()) / float(edge.width * edge.height)
            if busy > float(p.get("busy_threshold", 18)):
                auto_backing = min(float(p.get("auto_backing_max", 0.6)),
                                   float(p.get("auto_backing_max", 0.6)) * (busy / 40.0))
            os.unlink(probe_png)
        except Exception:
            auto_backing = 0.0
    p = dict(p)
    p["backing"] = max(float(p.get("backing") or 0), auto_backing)

    total = max(1, int(round(duration * fps)))
    tmp = tempfile.mkdtemp(prefix="bt_")
    try:
        # measure once
        m = ImageDraw.Draw(Image.new("RGBA", (8, 8)))
        ar_box = m.textbbox((0, 0), p["text_ar"], font=f_ar, direction="rtl", language="ar")
        ar_w, ar_h = ar_box[2] - ar_box[0], ar_box[3] - ar_box[1]
        en_w = latin_width(f_en, str(p.get("text_en", "")).upper(), tracking)
        rule_w = float(p.get("rule_width", 180)) * k
        block_h = ar_h + 42 * k + 3 + 42 * k + f_en.size
        top = cy - block_h / 2

        for i in range(total):
            t = i / fps
            a_in = ease(t / in_s, p.get("ease", "outExpo")) if in_s else 1.0
            a_out = 1.0
            if duration > out_s:
                a_out = 1 - ease((t - (duration - out_s)) / out_s, "inOutCubic")
            alpha = max(0.0, min(a_in, a_out))
            layer = Image.new("RGBA", (out_w, out_h), (0, 0, 0, 0))
            if alpha <= 0.001:
                layer.save(os.path.join(tmp, "%05d.png" % i))
                continue
            d = ImageDraw.Draw(layer)

            # Arabic line: rises 46 px with a soft mask reveal
            ay = top + (1 - a_in) * 46 * k
            a_alpha = int(255 * min(1.0, a_in * 1.6) * alpha)
            if float(p.get("backing") or 0) > 0:
                plate = text_with_backing(
                    (out_w, out_h),
                    [(out_w / 2 - ar_w / 2, ay + ar_box[1], out_w / 2 + ar_w / 2, ay + ar_box[3])],
                    p.get("backing_color") or "#0B0A08",
                    pad=int(70 * k), blur=int(30 * k),
                    opacity=float(p["backing"]) * min(1.0, a_in * 1.4) * alpha)
                layer = Image.alpha_composite(layer, plate)
                d = ImageDraw.Draw(layer)
            d.text((out_w / 2, ay), p["text_ar"], font=f_ar,
                   fill=cream[:3] + (a_alpha,), anchor="ma",
                   direction="rtl", language="ar")

            # gold rule grows from the centre
            r_prog = ease(min(1.0, max(0.0, (a_in - 0.35) / 0.65)), "outCubic")
            ry = ay + ar_h + 34 * k
            if p.get("rule", True) and r_prog > 0:
                rw = rule_w * r_prog
                d.rounded_rectangle([out_w / 2 - rw / 2, ry, out_w / 2 + rw / 2, ry + 3],
                                    radius=2, fill=gold[:3] + (int(240 * alpha),))

            # Latin line: tracking collapses from +26 to the set value
            if p.get("text_en"):
                e_prog = ease(min(1.0, max(0.0, (a_in - 0.45) / 0.55)), "outExpo")
                tr = tracking + 26 * k * (1 - e_prog)
                ey = ry + 30 * k + (1 - e_prog) * 18 * k
                draw_latin_tracked(d, (out_w / 2, ey), str(p["text_en"]).upper(), f_en,
                                   gold[:3] + (int(255 * e_prog * alpha),), tr)

            if alpha < 0.999:
                a = layer.getchannel("A").point(lambda v: int(v * alpha))
                layer.putalpha(a)
            layer.save(os.path.join(tmp, "%05d.png" % i))

        fc = (f"[0:v]scale={out_w}:{out_h}:force_original_aspect_ratio=increase,"
              f"crop={out_w}:{out_h},format=rgba[bg];"
              f"[bg][1:v]overlay=0:0:shortest=1,format=yuv420p[v]")
        cmd = [FFMPEG, "-v", "error", "-y",
               "-ss", str(start), "-t", str(duration), "-i", src,
               "-framerate", str(fps), "-start_number", "0", "-i", os.path.join(tmp, "%05d.png"),
               "-filter_complex", fc, "-map", "[v]", "-an", "-t", str(duration),
               *encode_args(out_w, out_h, fps, crf), dst]
        run(cmd)
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


RENDERERS = {
    "golden_frame": render_golden_frame,
    "character_card": render_character_card,
    "bilingual_title": render_bilingual_title,
}

def _load_extra():
    """Batch-2 renderers live in their own module; imported on first use so the
    two modules never import each other while one is still initialising."""
    if any(k in RENDERERS for k in ("logo_intro", "outro_card")):
        return
    try:
        import emrender_extra as _extra
        RENDERERS.update(_extra.RENDERERS_EXTRA)
    except Exception as _e:
        sys.stderr.write("extra renderers not loaded: %s\n" % _e)


# ---------------------------------------------------------------- CLI


def load_template(path):
    with open(os.path.join(path, "template.json"), encoding="utf-8") as f:
        return json.load(f)


def merge_params(tpl, overrides):
    p = {}
    for spec in tpl.get("params", []):
        p[spec["key"]] = spec.get("default")
    p.update({k: v for k, v in tpl.get("bindings", {}).items()})
    p.update(overrides or {})
    return p


def cmd_render(args):
    tpl_dir = args.template if os.path.isabs(args.template) else os.path.join(HERE, args.template)
    tpl = load_template(tpl_dir)
    overrides = {}
    if args.params:
        with open(args.params, encoding="utf-8") as f:
            overrides = json.load(f)
    _load_extra()
    p = merge_params(tpl, overrides)
    for key, v in list(p.items()):
        if isinstance(v, str) and not v.startswith(("#", "http")):
            cand = os.path.join(tpl_dir, v)
            if os.path.exists(cand):
                p[key] = cand
    out = tpl["output"]
    w = args.width or out["width"]
    h = args.height or out["height"]
    fps = args.fps or out["fps"]
    dur = args.duration or float(tpl.get("timing", {}).get("preview_seconds", 4))
    fn = RENDERERS[tpl["renderer"]]
    global _ASS_FPS, _ASS_FRAME, _ASS_NOW
    del _ASS_LINES[:]
    _ASS_FPS, _ASS_FRAME, _ASS_NOW = float(fps), 0, 0.0
    fn(tpl, p, args.input, args.output, args.start, dur, w, h, fps, args.crf)
    _burn_arabic(args.output, w, h, fps, dur)
    print(json.dumps({"ok": True, "output": args.output, "template": tpl["id"],
                      "duration": dur, "size": [w, h], "fps": fps}, ensure_ascii=True))


def cmd_list(args):
    root = os.path.join(HERE, "pack")
    rows = []
    for name in sorted(os.listdir(root)):
        d = os.path.join(root, name)
        if os.path.isfile(os.path.join(d, "template.json")):
            t = load_template(d)
            rows.append({"id": t["id"], "name": t["name"], "category": t.get("category"),
                         "params": len(t.get("params", []))})
    print(json.dumps(rows, ensure_ascii=True, indent=2))


def cmd_registry(args):
    root = os.path.join(HERE, "pack")
    out = {"schema": "elmohamdy.templates/1", "engine": "emrender.py", "templates": []}
    for name in sorted(os.listdir(root)):
        d = os.path.join(root, name)
        if os.path.isfile(os.path.join(d, "template.json")):
            out["templates"].append(load_template(d))
    path = os.path.join(HERE, "templates.registry.json")
    with open(path, "w", encoding="utf-8") as f:
        json.dump(out, f, ensure_ascii=False, indent=2)
    print(path, len(out["templates"]))


def main():
    ap = argparse.ArgumentParser(description="Elmohamdy Studio template engine")
    sub = ap.add_subparsers(dest="cmd", required=True)

    r = sub.add_parser("render")
    r.add_argument("--template", required=True)
    r.add_argument("--input", required=True)
    r.add_argument("--output", required=True)
    r.add_argument("--params")
    r.add_argument("--start", type=float, default=0.0)
    r.add_argument("--duration", type=float)
    r.add_argument("--width", type=int)
    r.add_argument("--height", type=int)
    r.add_argument("--fps", type=float)
    r.add_argument("--crf", type=int, default=18)
    r.set_defaults(func=cmd_render)

    l = sub.add_parser("list")
    l.set_defaults(func=cmd_list)

    g = sub.add_parser("registry")
    g.set_defaults(func=cmd_registry)

    args = ap.parse_args()
    args.func(args)


if __name__ == "__main__":
    main()
