#!/usr/bin/env python3
"""Studio asset library: an index of an assets folder and an automatic
asset picker. Free, offline, standard library plus ffprobe (FFmpeg).

  asset_library.py index ASSETS_DIR INDEX.json
  asset_library.py pick  INDEX.json SEGMENTS.json PLAN.json [--gap 2]

INDEX: every image, video and audio file under ASSETS_DIR with its kind,
duration, size, sha256 (identity), alpha flag, and tags. Tags come from the
folder names, the file name, and an optional sidecar file NAME.json beside
the asset: {"tags": [...], "role": "overlay|title|motion|sfx|bg",
"use": "when to use it", "how": {"blend": "screen", "opacity": 0.9}}.
Nothing is guessed from pixels, and no asset is ever modified or moved.

SEGMENTS: the typed script as a list of {"start": s, "end": s, "text": "..."}
(an optional "want": ["tag"...] or "role" narrows it). The picker scores each
segment against the asset tags, never repeats an asset within --gap segments,
leaves a segment empty when nothing matches (no filler), and writes PLAN with
the reason for every choice. PLAN placements are Studio AddClip inputs keyed by
the asset's sha ("asset:<sha12>"); Studio maps them to bin ids on import."""
import argparse, hashlib, json, os, re, subprocess, sys

KINDS = {".png": "image", ".jpg": "image", ".jpeg": "image", ".webp": "image",
         ".gif": "image", ".mp4": "video", ".mov": "video", ".webm": "video",
         ".mkv": "video", ".wav": "audio", ".mp3": "audio", ".m4a": "audio",
         ".ogg": "audio", ".flac": "audio"}
ROLE_HINTS = {"overlay": "overlay", "overlays": "overlay", "title": "title", "titles": "title",
              "lowerthird": "title", "motion": "motion", "graphics": "motion", "sfx": "sfx",
              "sound": "sfx", "bg": "bg", "background": "bg", "backgrounds": "bg"}
STOP = set("a an the of to in on at and or for with is are was be this that it as by from".split())

def tokens(s):
    s = re.sub(r"([a-z])([A-Z])", r"\1 \2", s)
    return [t for t in re.split(r"[\W_]+", s.lower()) if t and t not in STOP and not t.isdigit()]

def probe(path):
    try:
        o = subprocess.run(["ffprobe", "-v", "error", "-show_entries",
            "stream=codec_type,pix_fmt,width,height:format=duration", "-of", "json", path],
            capture_output=True, text=True, timeout=30).stdout
        j = json.loads(o or "{}")
    except Exception:
        return {}
    st = (j.get("streams") or [{}])[0]
    d = (j.get("format") or {}).get("duration")
    pf = st.get("pix_fmt") or ""
    return {"duration": round(float(d), 3) if d and d != "N/A" else None,
            "width": st.get("width"), "height": st.get("height"),
            "alpha": any(x in pf for x in ("rgba", "yuva", "argb", "bgra", "gbrap", "pal8"))}

def build_index(root):
    items = []
    for dp, dn, fn in os.walk(root):
        dn.sort()
        for f in sorted(fn):
            ext = os.path.splitext(f)[1].lower()
            if ext not in KINDS:
                continue
            p = os.path.join(dp, f)
            rel = os.path.relpath(p, root)
            with open(p, "rb") as fh: h = hashlib.sha256(fh.read()).hexdigest()
            side = {}
            sp = os.path.splitext(p)[0] + ".json"
            if os.path.exists(sp):
                try: side = json.load(open(sp))
                except Exception: side = {}
            folders = rel.split(os.sep)[:-1]
            tags = []
            for part in folders + [os.path.splitext(f)[0]]:
                tags += tokens(part)
            tags += [t.lower() for t in side.get("tags", [])]
            role = side.get("role")
            if not role:
                for part in folders:
                    r = ROLE_HINTS.get(re.sub(r"[^a-z]", "", part.lower()))
                    if r: role = r
            item = {"id": "asset:" + h[:12], "sha256": h, "path": rel, "kind": KINDS[ext],
                    "role": role or ("sfx" if KINDS[ext] == "audio" else "overlay"),
                    "bytes": os.path.getsize(p), "tags": sorted(set(tags))}
            item.update(probe(p))
            if side.get("use"): item["use"] = side["use"]
            if side.get("how"): item["how"] = side["how"]
            items.append(item)
    return {"version": 1, "root": os.path.abspath(root), "count": len(items), "assets": items}

def pick(index, segs, gap):
    recent, plan = [], []
    for n, s in enumerate(segs):
        want = set(t.lower() for t in s.get("want", [])) | set(tokens(s.get("text", "")))
        best, why = None, None
        for a in index["assets"]:
            if s.get("role") and a["role"] != s["role"]: continue
            if a["id"] in recent: continue
            hit = sorted(want & set(a["tags"]))
            if not hit: continue
            score = len(hit) + (0.5 if s.get("want") and set(s["want"]) & set(a["tags"]) else 0)
            if a["kind"] == "video" and a.get("duration") and a["duration"] + 0.01 < (s["end"] - s["start"]) * 0.5:
                score -= 0.4
            if best is None or score > best[0]:
                best, why = (score, a), hit
        if best:
            a = best[1]
            dur = s["end"] - s["start"]
            if a["kind"] == "video" and a.get("duration"): dur = min(dur, a["duration"])
            recent = (recent + [a["id"]])[-gap:] if gap else []
            plan.append({"segment": n, "text": s.get("text", ""), "asset": a["id"], "path": a["path"],
                "role": a["role"], "start": round(s["start"], 3), "duration": round(dur, 3),
                "how": a.get("how", {}), "use": a.get("use", ""), "reason": "matched tags: " + ", ".join(why),
                "command": {"op": "addClipAtFirstFree", "mediaId": a["id"], "start": round(s["start"], 3)}})
        else:
            plan.append({"segment": n, "text": s.get("text", ""), "asset": None,
                         "reason": "no asset matches; left empty on purpose"})
        if not best and gap and recent: recent = recent[-gap:]
    return {"version": 1, "placements": plan, "used": len([p for p in plan if p["asset"]]), "segments": len(segs)}

if __name__ == "__main__":
    ap = argparse.ArgumentParser(); sub = ap.add_subparsers(dest="cmd", required=True)
    a = sub.add_parser("index"); a.add_argument("dir"); a.add_argument("out")
    b = sub.add_parser("pick"); b.add_argument("index"); b.add_argument("segments"); b.add_argument("out"); b.add_argument("--gap", type=int, default=2)
    x = ap.parse_args()
    if x.cmd == "index":
        i = build_index(x.dir); json.dump(i, open(x.out, "w"), indent=1, ensure_ascii=False)
        print(f"indexed {i['count']} assets", file=sys.stderr)
    else:
        r = pick(json.load(open(x.index)), json.load(open(x.segments)), x.gap)
        json.dump(r, open(x.out, "w"), indent=1, ensure_ascii=False)
        print(f"{r['used']}/{r['segments']} segments got an asset", file=sys.stderr)
