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

def tool(name):
    """The ffmpeg beside this script first, then PATH - the app ships its own."""
    here = os.path.dirname(os.path.abspath(__file__))
    for candidate in (os.path.join(here, name + (".exe" if os.name == "nt" else "")),
                      os.path.join(os.path.dirname(os.path.dirname(here)), name + (".exe" if os.name == "nt" else ""))):
        if os.path.isfile(candidate):
            return candidate
    from shutil import which
    found = which(name)
    if not found:
        raise SystemExit("مش لاقي " + name + " جنب البرنامج ولا على المسار")
    return found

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
    a = ap.parse_args()

    faults, notes = [], {}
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
        print(json.dumps({"ok": ok, "file": path, "measured": notes,
                          "faults": faults, "said": said}, ensure_ascii=False))
        return 0 if ok else 1
    for line in said:
        print(line)
    return 0 if ok else 1

if __name__ == "__main__":
    sys.exit(main())
