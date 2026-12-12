#!/usr/bin/env python3
"""Extra renderers for the Elmohamdy Studio template pack (batch 2)."""
import math
import os
import shutil
import subprocess
import tempfile

from PIL import Image, ImageDraw, ImageFilter

import emrender as E


def _k(out_w):
    return out_w / 1080.0


def _frames_dir():
    return tempfile.mkdtemp(prefix="tpl_")


def _overlay_render(frames_dir, src, dst, out_w, out_h, fps, duration, start, crf):
    fc = (f"[0:v]scale={out_w}:{out_h}:force_original_aspect_ratio=increase,"
          f"crop={out_w}:{out_h},format=rgba[bg];"
          f"[bg][1:v]overlay=0:0:shortest=1,format=yuv420p[v]")
    E.run(["ffmpeg", "-v", "error", "-y", "-ss", str(start), "-t", str(duration), "-i", src,
           "-framerate", str(fps), "-start_number", "0", "-i", os.path.join(frames_dir, "%05d.png"),
           "-filter_complex", fc, "-map", "[v]", "-an", "-t", str(duration),
           *E.encode_args(out_w, out_h, fps, crf), dst])


def _bg_video(src, out_w, out_h, duration, start, dim, tmp):
    """One darkened still of the source, used as the plate for cards and intros."""
    png = os.path.join(tmp, "bg.png")
    E.run(["ffmpeg", "-v", "error", "-y", "-ss", str(start + 0.3), "-i", src,
           "-frames:v", "1", "-vf",
           f"scale={out_w}:{out_h}:force_original_aspect_ratio=increase,crop={out_w}:{out_h},"
           f"{E.tone(brightness=-0.55 * dim / 2.0, saturation=0.9)}", png])
    return Image.open(png).convert("RGB")


# ---------------------------------------------------------------- 4. logo intro
def render_logo_intro(tpl, p, src, dst, start, duration, out_w, out_h, fps, crf):
    k = _k(out_w)
    accent = E.rgba(p["accent"])
    tmp = _frames_dir()
    try:
        base = _bg_video(src, out_w, out_h, duration, start, float(p.get("dim", 0.75)), tmp)
        logo = Image.open(p["logo"]).convert("RGBA")
        target = int(float(p.get("logo_size", 460)) * k)
        logo.thumbnail((target, target), Image.LANCZOS)
        # The Latin line's size is the one the template declares; size_sub is
        # the older name for it, kept so an old params file still renders.
        f_sub = E.font(p.get("font_en", "Bebas Neue"),
                       int(float(p.get("size_en") or p.get("size_sub") or 40) * k))
        f_ar = E.fit_font(p.get("font_ar", "Almarai"), int(float(p.get("size_ar", 54)) * k),
                          p.get("text_ar", ""), out_w * 0.92)
        total = max(1, int(round(duration * fps)))
        in_s = float(p.get("in_ms", 900)) / 1000.0
        sweep_at = float(p.get("sweep_at_ms", 1100)) / 1000.0
        for i in range(total):
            t = i / fps
            prog = E.ease(min(1.0, t / in_s), "outExpo")
            layer = base.copy().convert("RGBA")
            veil = Image.new("RGBA", (out_w, out_h), E.rgba(p.get("veil_color", "#0A0908"))[:3]
                             + (int(255 * float(p.get("veil", 0.45))),))
            layer = Image.alpha_composite(layer, veil)

            sc = 0.82 + 0.18 * prog
            lg = logo.resize((max(1, int(logo.width * sc)), max(1, int(logo.height * sc))), Image.LANCZOS)
            cx, cy = out_w // 2, int(out_h * float(p.get("pos_y", 0.42)))
            # glow
            glow = Image.new("RGBA", (out_w, out_h), (0, 0, 0, 0))
            gd = ImageDraw.Draw(glow)
            gd.ellipse([cx - lg.width * 0.6, cy - lg.height * 0.6,
                        cx + lg.width * 0.6, cy + lg.height * 0.6],
                       fill=accent[:3] + (int(70 * prog),))
            layer = Image.alpha_composite(layer, glow.filter(ImageFilter.GaussianBlur(40 * k)))
            a = lg.getchannel("A").point(lambda v: int(v * prog))
            lg.putalpha(a)
            layer.paste(lg, (cx - lg.width // 2, cy - lg.height // 2), lg)

            d = ImageDraw.Draw(layer)
            tp = E.ease(min(1.0, max(0.0, (t - in_s * 0.55) / (in_s * 0.9))), "outCubic")
            # The Latin line follows the Arabic one, whatever size it is:
            # a fixed offset put it under a big name instead of below it.
            y_ar = cy + lg.height // 2 + 46 * k + (1 - tp) * 24 * k
            if p.get("text_ar"):
                d.text((out_w // 2, y_ar),
                       p["text_ar"], font=f_ar, fill=E.rgba(p.get("text_color", "#F6F0E4"))[:3]
                       + (int(255 * tp),), anchor="ma", direction="rtl", language="ar")
            if p.get("text_en"):
                y_en = y_ar + int(f_ar.size * (1.15 if p.get("text_ar") else 0.35))
                E.draw_latin_tracked(d, (out_w // 2, y_en),
                                     str(p["text_en"]).upper(), f_sub, accent[:3] + (int(255 * tp),),
                                     float(p.get("tracking", 8)) * k)
            # light sweep
            sp = (t - sweep_at) / 0.7
            if 0 <= sp <= 1:
                band = Image.new("RGBA", (out_w, out_h), (0, 0, 0, 0))
                x = int(-out_w * 0.4 + (out_w * 1.8) * sp)
                ImageDraw.Draw(band).polygon(
                    [(x, 0), (x + out_w * 0.12, 0), (x - out_w * 0.07, out_h), (x - out_w * 0.19, out_h)],
                    fill=(255, 255, 255, 26))
                layer = Image.alpha_composite(layer, band.filter(ImageFilter.GaussianBlur(18 * k)))
            out = Image.new("RGBA", (out_w, out_h), (0, 0, 0, 255))
            out = Image.alpha_composite(out, layer)
            out.convert("RGB").save(os.path.join(tmp, "%05d.png" % i))
        _overlay_render(tmp, src, dst, out_w, out_h, fps, duration, start, crf)
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


# ---------------------------------------------------------------- 5. outro card
def render_outro_card(tpl, p, src, dst, start, duration, out_w, out_h, fps, crf):
    k = _k(out_w)
    accent = E.rgba(p["accent"])
    cream = E.rgba(p.get("text_color", "#F6F0E4"))
    tmp = _frames_dir()
    try:
        base = _bg_video(src, out_w, out_h, duration, start, float(p.get("dim", 0.85)), tmp)
        logo = None
        if p.get("logo") and os.path.exists(str(p["logo"])):
            logo = Image.open(p["logo"]).convert("RGBA")
            target = int(float(p.get("logo_size", 300)) * k)
            logo.thumbnail((target, target), Image.LANCZOS)
        f_name = E.font(p.get("font_ar", "Almarai"), int(float(p.get("size_name", 66)) * k))
        f_en = E.font(p.get("font_en", "Bebas Neue"), int(float(p.get("size_en", 34)) * k))
        f_line = E.font("Tajawal-Regular", int(float(p.get("size_line", 30)) * k))
        lines = p.get("lines") or []
        total = max(1, int(round(duration * fps)))
        in_s = float(p.get("in_ms", 700)) / 1000.0
        for i in range(total):
            t = i / fps
            a = E.ease(min(1.0, t / in_s), "outExpo")
            layer = base.copy().convert("RGBA")
            layer = Image.alpha_composite(layer, Image.new(
                "RGBA", (out_w, out_h), E.rgba(p.get("veil_color", "#080706"))[:3]
                + (int(255 * float(p.get("veil", 0.6))),)))
            y = int(out_h * float(p.get("pos_y", 0.44)))
            if logo:
                lg = logo.copy()
                lg.putalpha(lg.getchannel("A").point(lambda v: int(v * a)))
                layer.paste(lg, (int(out_w // 2 - lg.width // 2), int(y - lg.height - 30 * k)), lg)
            d = ImageDraw.Draw(layer)
            if p.get("name_ar"):
                d.text((out_w // 2, y), p["name_ar"], font=f_name, fill=cream[:3] + (int(255 * a),),
                       anchor="ma", direction="rtl", language="ar")
            y += f_name.size * 1.2
            if p.get("name_en"):
                E.draw_latin_tracked(d, (out_w // 2, y), str(p["name_en"]).upper(), f_en,
                                     accent[:3] + (int(255 * a),), float(p.get("tracking", 9)) * k)
            y += f_en.size * 1.6
            rw = 150 * k * E.ease(min(1.0, max(0.0, (a - 0.4) / 0.6)), "outCubic")
            d.rounded_rectangle([out_w // 2 - rw / 2, y, out_w // 2 + rw / 2, y + 3], radius=2,
                                fill=accent[:3] + (int(230 * a),))
            y += 34 * k
            for n, line in enumerate(lines):
                la = E.ease(min(1.0, max(0.0, (t - in_s * (0.5 + 0.15 * n)) / in_s)), "outCubic")
                d.text((out_w // 2, y), line, font=f_line,
                       fill=E.rgba(p.get("line_color", "#CFC6B6"))[:3] + (int(255 * la),),
                       anchor="ma", direction="rtl" if p.get("lines_rtl", True) else None,
                       language="ar" if p.get("lines_rtl", True) else None)
                y += f_line.size * 1.55
            out = Image.new("RGBA", (out_w, out_h), (0, 0, 0, 255))
            out = Image.alpha_composite(out, layer)
            out.convert("RGB").save(os.path.join(tmp, "%05d.png" % i))
        _overlay_render(tmp, src, dst, out_w, out_h, fps, duration, start, crf)
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


# ---------------------------------------------------------------- 6. Arabic captions
def render_arabic_captions(tpl, p, src, dst, start, duration, out_w, out_h, fps, crf):
    k = _k(out_w)
    cream = E.rgba(p.get("text_color", "#FFFFFF"))
    accent = E.rgba(p.get("accent", "#F2C14E"))
    f = E.font(p.get("font_ar", "Almarai"), int(float(p.get("size", 62)) * k))
    caps = p.get("lines") or []
    max_w = out_w * float(p.get("max_width", 0.86))
    total = max(1, int(round(duration * fps)))
    tmp = _frames_dir()
    try:
        for i in range(total):
            t = i / fps
            layer = Image.new("RGBA", (out_w, out_h), (0, 0, 0, 0))
            d = ImageDraw.Draw(layer)
            cur = None
            for c in caps:
                if float(c["start"]) <= t <= float(c["end"]):
                    cur = c
                    break
            if cur:
                words = cur["text"].split()
                dur = max(0.001, float(cur["end"]) - float(cur["start"]))
                # wrap into rows of max_w
                rows, row = [], []
                for w in words:
                    trial = " ".join(row + [w])
                    if d.textlength(trial, font=f, direction="rtl", language="ar") > max_w and row:
                        rows.append(row)
                        row = [w]
                    else:
                        row.append(w)
                if row:
                    rows.append(row)
                y = out_h * float(p.get("pos_y", 0.72)) - (len(rows) - 1) * f.size * 0.7
                idx = 0
                for r in rows:
                    txt = " ".join(r)
                    # word-by-word reveal
                    reveal = sum(1 for _ in r)
                    shown = min(reveal, int(max(0.0, (t - float(cur["start"])) / dur) * reveal) + 1)
                    part = " ".join(r[:shown])
                    bbox = d.textbbox((0, 0), txt, font=f, direction="rtl", language="ar")
                    tw = bbox[2] - bbox[0]
                    if float(p.get("backing", 0.45)) > 0:
                        plate = Image.new("RGBA", (out_w, out_h), (0, 0, 0, 0))
                        ImageDraw.Draw(plate).rounded_rectangle(
                            [out_w / 2 - tw / 2 - 26 * k, y - 14 * k,
                             out_w / 2 + tw / 2 + 26 * k, y + f.size * 1.25],
                            radius=14 * k, fill=(8, 7, 6, int(255 * float(p.get("backing", 0.45)))))
                        layer = Image.alpha_composite(layer, plate.filter(ImageFilter.GaussianBlur(8 * k)))
                        d = ImageDraw.Draw(layer)
                    # full line faint + spoken words solid, current word in accent
                    d.text((out_w / 2, y), txt, font=f, fill=cream[:3] + (90,),
                           anchor="ma", direction="rtl", language="ar")
                    d.text((out_w / 2, y), part, font=f, fill=cream[:3] + (255,),
                           anchor="ma", direction="rtl", language="ar")
                    idx += len(r)
                    y += f.size * 1.4
            layer.save(os.path.join(tmp, "%05d.png" % i))
        _overlay_render(tmp, src, dst, out_w, out_h, fps, duration, start, crf)
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


# ---------------------------------------------------------------- 7. split screen
def render_split_screen(tpl, p, src, dst, start, duration, out_w, out_h, fps, crf):
    k = _k(out_w)
    # A second clip the person has not chosen yet must not stop the render:
    # the same clip beside itself is a real split screen.
    if not os.path.isfile(str(p.get("video_b") or "")):
        p = dict(p)
        p["video_b"] = src
    gap = float(p.get("gap", 10)) * k
    half_w = int((out_w - gap) / 2)
    gold = E.rgba(p.get("divider_color", "#C8A24A"))
    t0 = float(p.get("entry_ms", 400)) / 1000.0
    slide = max(0.05, float(p.get("slide_ms", 450)) / 1000.0)
    divider = os.path.join(tempfile.mkdtemp(prefix="sp_"), "d.png")
    ov = Image.new("RGBA", (out_w, out_h), (0, 0, 0, 0))
    ImageDraw.Draw(ov).rectangle([half_w, 0, half_w + gap, out_h], fill=gold)
    ov.save(divider)
    end_x = half_w + gap
    fc = (
        f"[0:v]scale={half_w}:{out_h}:force_original_aspect_ratio=increase,"
        f"crop={half_w}:{out_h},format=rgba[a];"
        f"[1:v]scale={half_w}:{out_h}:force_original_aspect_ratio=increase,"
        f"crop={half_w}:{out_h},format=rgba[b];"
        f"[a]pad={out_w}:{out_h}:0:0:color=black@0[ap];"
        f"[ap][2:v]overlay=0:0[base];"
        f"[base][b]overlay=x='{out_w}-({out_w}-{end_x})*min(1,(t-{t0})/{slide})':y=0:shortest=1[sp];"
        f"[sp][3:v]overlay=0:0:shortest=1,format=yuv420p[v]"
    )
    E.run(["ffmpeg", "-v", "error", "-y", "-ss", str(start), "-t", str(duration), "-i", src,
           "-ss", str(start), "-t", str(duration), "-i", p["video_b"],
           "-loop", "1", "-i", divider, "-loop", "1", "-i", divider,
           "-filter_complex", fc, "-map", "[v]", "-an", "-t", str(duration),
           *E.encode_args(out_w, out_h, fps, crf), dst])


# ---------------------------------------------------------------- 8. clone / glitch
def render_clone_glitch(tpl, p, src, dst, start, duration, out_w, out_h, fps, crf):
    k = _k(out_w)
    off = float(p.get("offset", 120)) * k
    op = float(p.get("opacity", 0.55))
    shift = int(float(p.get("rgb_shift", 6)) * k)
    pop = float(p.get("pop_ms", 220)) / 1000.0
    fc = (
        f"[0:v]scale={out_w}:{out_h}:force_original_aspect_ratio=increase,crop={out_w}:{out_h},"
        f"split=3[base][c1][c2];"
        f"[c1]scale={out_w}:{out_h},colorchannelmixer=aa={op},hue=s=0.6,"
        f"pad={out_w + int(off * 2)}:{out_h}:{int(off)}:0:color=black@0,"
        f"crop={out_w}:{out_h}:0:0[c1x];"
        f"[c2]scale={out_w}:{out_h},colorchannelmixer=aa={op * 0.8},hue=s=0.4,"
        f"pad={out_w + int(off * 2)}:{out_h}:0:0:color=black@0,"
        f"crop={out_w}:{out_h}:{int(off * 2)}:0[c2x];"
        f"[base][c1x]overlay=0:0[o1];"
        f"[o1][c2x]overlay=0:0[o2];"
        f"[o2]rgbashift=rh={shift}:bh=-{shift},"
        f"{E.tone(contrast=1.06, saturation=1.08)},"
        f"noise=alls={int(float(p.get('grain', 6)))}:allf=t,format=yuv420p[v]"
    )
    E.run(["ffmpeg", "-v", "error", "-y", "-ss", str(start), "-t", str(duration), "-i", src,
           "-filter_complex", fc, "-map", "[v]", "-an", "-t", str(duration),
           *E.encode_args(out_w, out_h, fps, crf), dst])


# ---------------------------------------------------------------- 9. 3D card
def render_card_3d(tpl, p, src, dst, start, duration, out_w, out_h, fps, crf):
    k = _k(out_w)
    accent = E.rgba(p["accent"])
    cream = E.rgba(p.get("text_color", "#F6F0E4"))
    tmp = _frames_dir()
    try:
        base = _bg_video(src, out_w, out_h, duration, start, float(p.get("dim", 0.55)), tmp)
        cw = int(float(p.get("card_width", 720)) * k)
        chh = int(float(p.get("card_height", 440)) * k)
        card = Image.new("RGBA", (cw, chh), (0, 0, 0, 0))
        d = ImageDraw.Draw(card)
        d.rounded_rectangle([0, 0, cw - 1, chh - 1], radius=int(22 * k),
                            fill=E.rgba(p.get("panel_color", "#12100D"))[:3]
                            + (int(255 * float(p.get("panel_alpha", 0.92))),))
        d.rounded_rectangle([0, 0, cw - 1, chh - 1], radius=int(22 * k),
                            outline=accent[:3] + (200,), width=max(1, int(2 * k)))
        if p.get("photo") and os.path.exists(str(p["photo"])):
            ph = E.cover_crop(Image.open(p["photo"]).convert("RGB"), cw, int(chh * 0.58),
                              float(p.get("focus_x", 0.5)), float(p.get("focus_y", 0.4)))
            card.paste(ph, (0, 0))
        f1 = E.fit_font(p.get("font_ar", "Almarai"), int(float(p.get("size_ar", 52)) * k),
                        p.get("text_ar", ""), cw * 0.86)
        f2 = E.font(p.get("font_en", "Bebas Neue"), int(float(p.get("size_en", 30)) * k))
        # The card is pasted centred at (cx, cy) once it has settled, so the
        # Arabic burned in afterwards lands on the card and not on the frame.
        cx = out_w // 2
        cy = int(out_h * float(p.get("pos_y", 0.5)))
        E._ASS_OFFSET = (cx - cw / 2.0, cy - chh / 2.0)
        # The two lines sit on the card's bottom edge, whatever size they are:
        # a bigger name used to push the Latin line off the card.
        gap = int(f1.size * 0.34)
        block = f1.size + gap + f2.size
        # The name goes under the photo, and the card is only so tall: a size
        # that would not fit there is brought down until it does.
        room = chh - int(chh * 0.60) - int(24 * k)
        if block > room:
            shrink = max(0.3, (room - f2.size) / float(f1.size * 1.34))
            f1 = E.font(p.get("font_ar", "Almarai"), max(12, int(f1.size * shrink)))
            gap = int(f1.size * 0.34)
            block = f1.size + gap + f2.size
        y_ar = chh - int(24 * k) - block
        try:
            d.text((cw - 30 * k, y_ar), p.get("text_ar", "اسم البطل"), font=f1,
                   fill=cream, anchor="ra", direction="rtl", language="ar")
            d.text((cw - 30 * k, y_ar + f1.size + gap), str(p.get("text_en", "")).upper(),
                   font=f2, fill=accent, anchor="ra")
        finally:
            E._ASS_OFFSET = (0.0, 0.0)
        total = max(1, int(round(duration * fps)))
        in_s = float(p.get("in_ms", 800)) / 1000.0
        tilt = float(p.get("tilt", 16))
        for i in range(total):
            t = i / fps
            a = E.ease(min(1.0, t / in_s), "outExpo")
            ang = tilt * (1 - a)
            layer = base.copy().convert("RGBA")
            c2 = card.copy()
            c2.putalpha(c2.getchannel("A").point(lambda v: int(v * a)))
            # fake 3D: horizontal squeeze that settles, plus drop shadow
            squeeze = 0.86 + 0.14 * a
            c2 = c2.resize((max(1, int(cw * squeeze)), chh), Image.BICUBIC)
            shadow = Image.new("RGBA", (c2.width + 80, c2.height + 80), (0, 0, 0, 0))
            ImageDraw.Draw(shadow).rounded_rectangle(
                [40, 46, c2.width + 40, c2.height + 40], radius=int(22 * k),
                fill=(0, 0, 0, 160))
            layer = Image.alpha_composite(layer, Image.new("RGBA", (out_w, out_h), (0, 0, 0, 0)))
            cx = out_w // 2
            cy = int(out_h * float(p.get("pos_y", 0.5)))
            sh = Image.new("RGBA", (out_w, out_h), (0, 0, 0, 0))
            sh_blur = shadow.filter(ImageFilter.GaussianBlur(26 * k))
            sh.paste(sh_blur, (int(cx - c2.width // 2 - 40), int(cy - c2.height // 2 - 40)), sh_blur)
            layer = Image.alpha_composite(layer, sh)
            layer.paste(c2, (int(cx - c2.width // 2), int(cy - c2.height // 2)), c2)
            out = Image.new("RGBA", (out_w, out_h), (0, 0, 0, 255))
            out = Image.alpha_composite(out, layer)
            out.convert("RGB").save(os.path.join(tmp, "%05d.png" % i))
        _overlay_render(tmp, src, dst, out_w, out_h, fps, duration, start, crf)
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


# ---------------------------------------------------------------- 10. lower third
def render_lower_third(tpl, p, src, dst, start, duration, out_w, out_h, fps, crf):
    k = _k(out_w)
    accent = E.rgba(p["accent"])
    cream = E.rgba(p.get("text_color", "#F6F0E4"))
    muted = E.rgba(p.get("role_color", "#C9BFAC"))
    f_name = E.font(p.get("font_ar", "Almarai"), int(float(p.get("size_name", 58)) * k))
    f_role = E.font("Tajawal-Regular", int(float(p.get("size_role", 32)) * k))
    f_en = E.font(p.get("font_en", "Bebas Neue"), int(float(p.get("size_en", 26)) * k))
    tmp = _frames_dir()
    try:
        total = max(1, int(round(duration * fps)))
        in_s = float(p.get("in_ms", 520)) / 1000.0
        out_s = float(p.get("out_ms", 380)) / 1000.0
        margin = 64 * k
        for i in range(total):
            t = i / fps
            a_in = E.ease(min(1.0, t / in_s), "outExpo")
            a_out = 1.0
            if duration > out_s:
                a_out = 1 - E.ease(max(0.0, (t - (duration - out_s)) / out_s), "inOutCubic")
            a = min(a_in, a_out)
            layer = Image.new("RGBA", (out_w, out_h), (0, 0, 0, 0))
            if a > 0.001:
                d = ImageDraw.Draw(layer)
                x = margin - (1 - a_in) * 60 * k
                y = out_h * float(p.get("pos_y", 0.78))
                pad = 26 * k
                # The Latin name sits on the left of the same row, so the
                # panel has to be wide enough for it too: it used to run
                # under the Arabic name.
                en_lines = [str(p[k]).upper() for k in ("name_en", "role_en") if p.get(k)]
                en_w = (max(f_en.getlength(t) for t in en_lines) + 26 * k
                        if en_lines else 0.0)
                box_w = max(f_name.getlength(p.get("name_ar", "")),
                            f_role.getlength(p.get("role_ar", ""))) + pad * 2 + 14 * k + en_w
                box_h = f_name.size + f_role.size + pad * 2.2
                d.rounded_rectangle([x, y, x + box_w, y + box_h], radius=10 * k,
                                    fill=E.rgba(p.get("panel_color", "#0C0B09"))[:3]
                                    + (int(235 * a),))
                d.rectangle([x, y, x + 6 * k, y + box_h], fill=accent[:3] + (int(255 * a),))
                d.text((x + box_w - pad, y + pad * 0.55), p.get("name_ar", ""), font=f_name,
                       fill=cream[:3] + (int(255 * a),), anchor="ra", direction="rtl", language="ar")
                d.text((x + box_w - pad, y + pad * 0.55 + f_name.size * 1.15), p.get("role_ar", ""),
                       font=f_role, fill=muted[:3] + (int(255 * a),), anchor="ra",
                       direction="rtl", language="ar")
                if p.get("name_en"):
                    d.text((x + pad, y + pad * 0.55 + f_name.size * 0.2),
                           str(p["name_en"]).upper(), font=f_en, fill=accent[:3] + (int(220 * a),),
                           anchor="la")
                if p.get("role_en"):
                    d.text((x + pad, y + pad * 0.55 + f_name.size * 1.15),
                           str(p["role_en"]).upper(), font=f_en,
                           fill=muted[:3] + (int(210 * a),), anchor="la")
            layer.save(os.path.join(tmp, "%05d.png" % i))
        _overlay_render(tmp, src, dst, out_w, out_h, fps, duration, start, crf)
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


RENDERERS_EXTRA = {
    "logo_intro": render_logo_intro,
    "outro_card": render_outro_card,
    "arabic_captions": render_arabic_captions,
    "split_screen": render_split_screen,
    "clone_glitch": render_clone_glitch,
    "card_3d": render_card_3d,
    "lower_third": render_lower_third,
}
