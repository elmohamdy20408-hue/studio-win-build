#!/usr/bin/env python3
"""One data shape for every scene, and the registry the app can build a menu from.

Canonical JSON the app writes for any scene:

    {
      "title":    "string",            optional
      "subtitle": "string",            optional
      "items":    [ {...}, {...} ]     optional, meaning depends on the scene
    }

An item may carry: label, value, value2, time, correct, colour.
Nothing is required: every scene falls back to its own default when a key is
absent, and the fallback is written down in the registry so the app can show it.
"""

PALETTE = ["#E2432F", "#1B2338", "#3DC8FF", "#FFC24B", "#7C4DFF", "#2FA35C"]


def _items(d):
    return [i for i in (d.get("items") or []) if isinstance(i, dict)]


def _labels(d):
    return [str(i.get("label", "")) for i in _items(d)]


def to_scene_data(scene, d):
    """Canonical document -> the keys that scene's draw function reads."""
    d = d or {}
    title, sub, items = d.get("title"), d.get("subtitle"), _items(d)
    t = lambda *keys: next((i.get(k) for i in items for k in keys if i.get(k) is not None), None)

    if scene == "kinetic":
        return {"words": [[l, "#FF4B2B", "#fff"] for l in _labels(d)] or None}
    if scene in ("liquid", "iso", "riso"):
        return {"title": title}
    if scene == "lineStory":
        return {"title": title, "suffix": sub or "",
                "series": [{"l": str(i.get("label", "")), "v": float(i.get("value", 0))} for i in items]}
    if scene == "donut":
        return {"title": title, "unit": sub or "",
                "parts": [{"l": str(i.get("label", "")), "v": float(i.get("value", 0)),
                           "c": i.get("colour") or PALETTE[n % len(PALETTE)]} for n, i in enumerate(items)]}
    if scene == "paper":
        return {"title": title}
    if scene == "chat":
        return {"msgs": [[str(i.get("label", "")), "#DCF8C6" if n % 2 else "#fff", 0.15 + n * 0.55]
                         for n, i in enumerate(items)] or None}
    if scene == "metro":
        return {"title": title}
    if scene == "route":
        return {"distance": sub or (str(items[0].get("value")) if items else None)}
    if scene == "flap":
        return {"word": title, "mode": "words"}
    if scene == "history":
        return {"title": title,
                "steps": [{"l": str(i.get("label", "")), "t": str(i.get("time", ""))} for i in items]}
    if scene == "countdown":
        return {"items": [{"n": str(n + 1), "l": str(i.get("label", ""))} for n, i in enumerate(items)]}
    if scene == "quiz":
        return {"q": title,
                "answers": [{"l": str(i.get("label", "")), "c": bool(i.get("correct"))} for i in items]}
    if scene == "receipt":
        return {"title": title,
                "rows": [{"l": str(i.get("label", "")), "v": float(i.get("value", 0))} for i in items]}
    if scene == "celebration":
        return {"word": title, "sub": sub}
    if scene == "matchStats":
        home = items[0] if len(items) > 0 else {}
        away = items[1] if len(items) > 1 else {}
        return {"home": {"name": home.get("label"), "score": home.get("value")},
                "away": {"name": away.get("label"), "score": away.get("value")},
                "stats": [{"l": str(i.get("label", "")), "h": float(i.get("value", 0)),
                           "a": float(i.get("value2", 0))} for i in items[2:]]}
    if scene == "islamicGeometry":
        return {"title": title, "sub": sub}
    if scene == "logoReveal":
        return {"name": title, "tagline": sub}
    if scene == "inkCalligraphy":
        return {"word": title, "sub": sub}
    if scene == "cameraHud":
        return {"label": title}
    if scene == "chalkboard":
        return {"title": title, "steps": _labels(d) or None}
    if scene == "particleWord":
        return {"word": title}
    if scene == "blueprintDraw":
        return {"title": title,
                "width": (str(items[0].get("value")) if len(items) > 0 else None),
                "height": (str(items[1].get("value")) if len(items) > 1 else None)}
    if scene == "neonSign":
        return {"word": title, "sub": sub}
    if scene == "spinningPaper":
        return {"paper": (str(items[0].get("label")) if items else None), "headline": title}
    if scene == "glitchTitle":
        return {"word": title, "sub": sub}
    if scene == "codeTyping":
        return {"file": sub, "lines": _labels(d) or None}
    if scene in ("dayToNight", "mazeSolver"):
        return {}
    if scene == "audiogram":
        return {"title": title, "speaker": sub,
                "wave": [float(i.get("value", 0)) for i in items] or None}
    if scene == "embroideryStitch":
        return {"word": title}
    if scene == "productSpin":
        return {"title": title, "sub": sub, "features": [{"l": str(i.get("label", ""))} for i in items]}
    if scene == "uiCursor":
        return {"label": title}
    if scene == "overheadRecipe":
        return {"title": title, "step": sub,
                "ingredients": [{"l": str(i.get("label", ""))} for i in items]}
    if scene == "retroTv":
        return {"channel": title}
    return {}


# scene id -> what it needs, the canonical keys it reads, and the fallback when a key is absent
REGISTRY = {
    "kinetic": ("none", ["title"], ["items[].label as the words"], "falls back to four built-in Arabic words"),
    "liquid": ("none", ["title"], [], "title defaults to «أشكال سائلة»"),
    "iso": ("none", ["title"], [], "title defaults to «المدينة الأيزومترية»"),
    "lineStory": ("data", ["title", "subtitle", "items[].label", "items[].value"], [], "with no items it draws nothing and says so in the log"),
    "donut": ("data", ["title", "subtitle", "items[].label", "items[].value", "items[].colour"], [], "with no items it draws nothing; colours cycle a six-colour palette"),
    "paper": ("none", ["title"], [], "title defaults to «مسرح الورق»"),
    "chat": ("data", ["items[].label"], [], "with no items it uses four built-in Arabic lines"),
    "metro": ("none", ["title"], [], "title defaults to «خريطة المترو»"),
    "route": ("none", ["subtitle", "items[0].value"], [], "distance defaults to 2,340 كم"),
    "flap": ("none", ["title"], [], "word defaults to «القاهرة»; word-level flaps only, letter flaps break Arabic"),
    "history": ("data", ["title", "items[].label", "items[].time"], [], "with no items it draws nothing"),
    "countdown": ("data", ["items[].label"], [], "numbers are generated from position; with no items it draws nothing"),
    "quiz": ("data", ["title", "items[].label", "items[].correct"], [], "with no items it draws nothing; no correct flag means nothing is marked"),
    "receipt": ("data", ["title", "items[].label", "items[].value"], [], "total is summed from the values"),
    "celebration": ("none", ["title", "subtitle"], [], "word defaults to «مبروك»"),
    "matchStats": ("data", ["items[0].label", "items[0].value", "items[1].label", "items[1].value", "items[2+].label", "items[2+].value", "items[2+].value2"], [], "with no items it shows two built-in teams and three stat rows"),
    "islamicGeometry": ("none", ["title", "subtitle"], [], "title defaults to «كل عام وأنتم بخير»"),
    "logoReveal": ("none", ["title", "subtitle"], [], "name defaults to «المحمدي استوديو»"),
    "inkCalligraphy": ("none", ["title", "subtitle"], [], "word defaults to «المحمدي»"),
    "cameraHud": ("none", ["title"], [], "label defaults to «خلف الكواليس»"),
    "chalkboard": ("data", ["title", "items[].label"], [], "with no items it shows three built-in steps"),
    "particleWord": ("none", ["title"], [], "word defaults to «المحمدي»"),
    "blueprintDraw": ("data", ["title", "items[0].value", "items[1].value"], [], "labels default to عرض and ارتفاع"),
    "neonSign": ("none", ["title", "subtitle"], [], "word defaults to «المحمدي», subtitle to «استوديو»"),
    "spinningPaper": ("none", ["title", "items[0].label"], [], "masthead defaults to «الخبر», headline to «عنوان الخبر»"),
    "glitchTitle": ("none", ["title", "subtitle"], [], "word defaults to «المحمدي»"),
    "risoPrint": ("none", ["title"], [], "title defaults to «بوستر»"),
    "codeTyping": ("data", ["subtitle", "items[].label"], [], "with no items it shows four built-in lines"),
    "dayToNight": ("none", [], [], "nothing to pass; it runs on time alone"),
    "mazeSolver": ("none", [], [], "nothing to pass; the maze and its solution are generated"),
    "audiogram": ("data", ["title", "subtitle", "items[].value"], [], "with no wave it draws a synthetic waveform"),
    "embroideryStitch": ("none", ["title"], [], "word defaults to «المحمدي»"),
    "productSpin": ("image", ["title", "subtitle", "items[].label"], [], "with no items no callouts are drawn; title defaults to «المنتج»"),
    "uiCursor": ("image", ["title"], [], "label defaults to «ديمو الواجهة»"),
    "overheadRecipe": ("image", ["title", "subtitle", "items[].label"], [], "with no items no ingredients drop; title defaults to «الوصفة»"),
    "retroTv": ("none", ["title"], [], "channel defaults to «قناة ١»"),
}
