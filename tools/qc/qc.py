#!/usr/bin/env python3
"""فحص الملف اللي التصدير كتبه.

The point of this is to catch the case where the program thinks it succeeded.
So it measures the file on disk and never the settings it asked for: duration
against the timeline, frame rate, resolution, whether there is sound and whether
that sound is silence, black frames where there should be picture, and a bitrate
so low the encoder gave up.

One short Arabic line when the file is sound. When it is not, the specific
fault and where - never a score.

    python -I qc.py --file <clip> [--expected-duration 12.4] [--expected-fps 30]
                    [--expected-size 1920x1080] [--allow-silence] [--json]
"""
import argparse, json, os, re, subprocess, sys

# Where the app keeps its own ffmpeg: beside the exe, which is a level above
# `resources\tools\qc`, and beside the python it ships in `python\`. Installed
# copies have nothing called ffmpeg on PATH, so every level is walked rather
# than guessed, and a caller that knows the folder says so with --tools-dir.
DIRS = []
JSON_MODE = False

def tool(name):
    """The program the app ships, found by walking up from here - never a guess."""
    exe = name + (".exe" if os.name == "nt" else "")
    roots = list(DIRS)
    here = os.path.dirname(os.path.abspath(__file__))
    walk = here
    for _ in range(6):
        roots.append(walk)
        walk = os.path.dirname(walk)
    if sys.executable:
        roots.append(os.path.dirname(os.path.abspath(sys.executable)))
        roots.append(os.path.dirname(os.path.dirname(os.path.abspath(sys.executable))))
    for root in roots:
        for candidate in (os.path.join(root, exe), os.path.join(root, name)):
            if os.path.isfile(candidate):
                return candidate
    from shutil import which
    found = which(name)
    if not found:
        raise SystemExit("مش لاقي " + name + " جنب البرنامج ولا على المسار")
    return found


def emit(line):
    """One line out as UTF-8 whatever the console code page is.

    A Windows console hands Python an ASCII stdout, and it then writes Arabic as
    \u0645 escapes - the sentence reaches the window unreadable. The bytes are
    written directly instead, so what the app shows is what the check said.
    """
    stream = getattr(sys.stdout, "buffer", None)
    if stream is None:
        print(line)
        return
    stream.write(line.encode("utf-8") + b"\n")
    stream.flush()

def run(args):
    return subprocess.run(args, capture_output=True, text=True, errors="replace")

def probe(ffprobe, path):
    out = run([ffprobe, "-v", "error", "-print_format", "json", "-show_format", "-show_streams", path])
    if out.returncode != 0:
        raise SystemExit("الملف مش مقروء: " + (out.stderr or "").strip()[:200])
    return json.loads(out.stdout or "{}")

def seconds(text):
    m = re.match(r"(\d+):(\d+):(\d+(?:\.\d+)?)", text.strip())
    if not m:
        return None
    return int(m.group(1)) * 3600 + int(m.group(2)) * 60 + float(m.group(3))

def main():
    ap = argparse.ArgumentParser(prog="qc.py")
    ap.add_argument("--file", required=True)
    ap.add_argument("--expected-duration", type=float)
    ap.add_argument("--expected-fps", type=float)
    ap.add_argument("--expected-size")
    ap.add_argument("--allow-silence", action="store_true")
    ap.add_argument("--min-bitrate", type=float, default=0.4, help="megabits per second")
    ap.add_argument("--max-black", type=float, default=0.4, help="longest acceptable black run, seconds")
    ap.add_argument("--json", action="store_true")
    ap.add_argument("--cover-at", type=float,
                    help="the second the cover is taken from, when a person picked one")
    ap.add_argument("--pack", action="store_true",
                    help="write the handoff sheet and a poster frame beside a file that passes")
    ap.add_argument("--tools-dir", action="append", default=[],
                    help="a folder to look in for ffmpeg and ffprobe, before the walk up from here")
    a = ap.parse_args()
    global JSON_MODE
    JSON_MODE = a.json
    DIRS[:] = [os.path.abspath(folder) for folder in a.tools_dir]

    faults, notes = [], {}
    packed = {}
    path = a.file
    if not os.path.isfile(path):
        faults.append("الملف مش موجود: " + path)
    elif os.path.getsize(path) == 0:
        faults.append("الملف فاضي، صفر بايت")

    info = {}
    if not faults:
        ffprobe, ffmpeg = tool("ffprobe"), tool("ffmpeg")
        info = probe(ffprobe, path)
        streams = info.get("streams") or []
        video = next((s for s in streams if s.get("codec_type") == "video"), None)
        audio = next((s for s in streams if s.get("codec_type") == "audio"), None)
        fmt = info.get("format") or {}
        if video is None:
            faults.append("مفيش صورة في الملف: ده مش فيديو")
        duration = float(fmt.get("duration") or (video or {}).get("duration") or 0)
        notes["duration"] = round(duration, 3)
        if video:
            num, _, den = (video.get("avg_frame_rate") or "0/1").partition("/")
            fps = (float(num) / float(den)) if float(den or 0) else 0.0
            notes.update(width=video.get("width"), height=video.get("height"), fps=round(fps, 3),
                         frames=int(video.get("nb_frames") or 0))
            if a.expected_fps and abs(fps - a.expected_fps) > max(0.05, a.expected_fps * 0.01):
                faults.append(f"معدل الإطارات {fps:g} مش {a.expected_fps:g}")
            if a.expected_size:
                got = f"{video.get('width')}x{video.get('height')}"
                if got != a.expected_size:
                    faults.append(f"المقاس {got} مش {a.expected_size}")
        if a.expected_duration:
            off = abs(duration - a.expected_duration)
            if off > max(0.3, a.expected_duration * 0.02):
                faults.append(f"المدة {duration:.2f} ثانية والمطلوب {a.expected_duration:.2f} - الملف اتقطع أو زاد")
        size_bytes = int(fmt.get("size") or os.path.getsize(path))
        mbps = (size_bytes * 8 / 1e6 / duration) if duration else 0.0
        notes["mbps"] = round(mbps, 2)
        notes["bytes"] = size_bytes
        if duration and mbps < a.min_bitrate:
            faults.append(f"معدل البت {mbps:.2f} ميجابت/ثانية - ده معناه إن الإنكودر استسلم")

        if audio is None:
            faults.append("مفيش صوت في الملف خالص")
        else:
            vol = run([ffmpeg, "-v", "info", "-i", path, "-map", "0:a:0", "-af", "volumedetect", "-f", "null", "-"])
            said = (vol.stderr or "")
            mean = re.search(r"mean_volume:\s*(-?\d+(?:\.\d+)?) dB", said)
            peak = re.search(r"max_volume:\s*(-?\d+(?:\.\d+)?) dB", said)
            mean_db = float(mean.group(1)) if mean else None
            peak_db = float(peak.group(1)) if peak else None
            notes["audio_mean_db"] = mean_db
            notes["audio_peak_db"] = peak_db
            if not a.allow_silence and (peak_db is None or peak_db < -50):
                faults.append("الصوت صامت: أعلى مستوى "
                              + (f"{peak_db:.0f} dB" if peak_db is not None else "مقروء")
                              + " - مفيش كلام مسموع")

        if duration:
            # One decode does both jobs: the pass that looks for black frames
            # also writes the cover, a quarter of the way in or a second in,
            # whichever comes first - the first frame is often a fade from
            # black. Taken from the file itself, so a vertical export gets a
            # vertical cover rather than a crop of one.
            at = min(1.0, max(0.0, duration * 0.25))
            if a.cover_at is not None:
                # The frame they chose, held inside the file: the last frame
                # is not a cover and a second past the end is not a frame.
                at = min(max(0.0, a.cover_at), max(0.0, duration - 0.05))
            frame = max(0, int(round(at * (notes.get("fps") or 30.0))))
            cover = os.path.splitext(os.path.abspath(path))[0] + "-cover.jpg"
            if a.pack:
                graph = (f"[0:v]split=2[bl][co];"
                         f"[bl]blackdetect=d={a.max_black}:pix_th=0.10[bd];"
                         f"[co]select='eq(n\\,{frame})'[img]")
                black = run([ffmpeg, "-v", "info", "-i", path, "-filter_complex", graph,
                             "-map", "[bd]", "-an", "-f", "null", "-",
                             "-map", "[img]", "-frames:v", "1", "-q:v", "3", "-y", cover])
                if black.returncode == 0 and os.path.isfile(cover):
                    packed["cover"] = cover
            else:
                black = run([ffmpeg, "-v", "info", "-i", path, "-vf",
                             f"blackdetect=d={a.max_black}:pix_th=0.10", "-an", "-f", "null", "-"])
            spans = re.findall(r"black_start:(\d+(?:\.\d+)?)\s+black_end:(\d+(?:\.\d+)?)", black.stderr or "")
            # a black tail after the last frame is not a fault; black in the middle is
            bad = [(float(s), float(e)) for s, e in spans if float(s) > 0.05 and float(e) < duration - 0.1]
            notes["black_spans"] = bad
            for start, end in bad:
                faults.append(f"فريمات سودة من {start:.2f} لـ {end:.2f} ثانية - المفروض يكون فيه صورة")

    ok = not faults
    if ok:
        said = [(f"الملف سليم: {notes.get('duration', 0):.2f} ثانية، "
                 f"{notes.get('width')}×{notes.get('height')}، "
                 f"{notes.get('fps', 0):g} إطار/ثانية، "
                 f"الصوت موجود، مفيش فريمات سودة، {notes.get('mbps', 0):.1f} ميجابت/ثانية.")]
    else:
        said = ["مشكلة: " + fault for fault in faults]

    if a.json:
        emit(json.dumps({"ok": ok, "file": path, "measured": notes,
                         "faults": faults, "said": said, "pack": packed}, ensure_ascii=False))
        return 0 if ok else 1
    for line in said:
        emit(line)
    return 0 if ok else 1

def entry():
    """A fault that stops the check is still reported as a fault, in the same shape.

    Without this, "مش لاقي ffprobe" left through stderr and reached the window as
    a run of \u0645 escapes. It leaves through the same door as every other
    answer instead.
    """
    try:
        return main()
    except SystemExit as stop:
        if stop.code not in (None, 0):
            text = str(stop.code)
            said = ["مشكلة: " + text]
            if JSON_MODE:
                emit(json.dumps({"ok": False, "faults": [text], "said": said}, ensure_ascii=False))
            else:
                for line in said:
                    emit(line)
        raise


if __name__ == "__main__":
    sys.exit(entry())
