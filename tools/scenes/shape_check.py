#!/usr/bin/env python3
"""Does the scene draw a word the same way the browser draws it as plain text?

A still picture cannot tell a correct Arabic glyph from a wrong one, so this
does not ask anyone to look and judge. It puts the same word in one page twice,
at the same size, in the same embedded face: once through the same canvas calls
the scenes make (font shorthand, textBaseline middle, direction rtl, fillText),
and once as ordinary page text. If the two are identical the shaping is the
browser's and it is right; if they differ, the scene is doing something to the
text that it should not.

    python shape_check.py --fonts <dir with the .ttf files> --out <png>
"""
import argparse, base64, json, os, sys, tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
if HERE not in sys.path:
    sys.path.insert(0, HERE)
import cdp

WORD = "أول عنصر"
SIZE = 150
PAGE = """<!doctype html><meta charset="utf-8">
<style>
  html,body{{margin:0;background:#111;color:#fff;font-family:"SceneDisplay",sans-serif}}
  .row{{padding:18px 24px;border-bottom:1px solid #333}}
  .label{{font-size:16px;color:#8a8a8a;font-family:monospace}}
  #plain{{font-weight:{weight};font-size:{size}px;line-height:1.4;direction:rtl;text-align:center}}
  canvas{{display:block;margin:0 auto}}
</style>
{facess}
<div class="row"><div class="label">drawn by the scene (canvas, same calls as template.html)</div>
<canvas id="c" width="1400" height="220"></canvas></div>
<div class="row"><div class="label">plain page text, same face, same size</div>
<div id="plain">{word}</div></div>
<script>
/* drawn only once the face has loaded, exactly as the scene does it: a canvas
   that draws before the font is ready falls back silently and the comparison
   would then be a comparison of two different faces */
window.DRAWN = (async () => {{
  await document.fonts.ready;
  await Promise.all([document.fonts.load('{weight} {size}px "SceneDisplay"')]);
  const c=document.getElementById('c'),g=c.getContext('2d');
  g.fillStyle='#111';g.fillRect(0,0,c.width,c.height);
  g.font='{weight} {size}px "SceneDisplay",sans-serif';
  g.fillStyle='#fff';g.textAlign='center';g.textBaseline='middle';g.direction='rtl';
  g.fillText({word_json},c.width/2,c.height/2);
  return true;
}})();
</script>
"""


def main():
    ap = argparse.ArgumentParser(prog="shape_check.py")
    ap.add_argument("--fonts", required=True, help="folder holding the scene face files")
    ap.add_argument("--out", required=True, help="where the comparison picture lands")
    ap.add_argument("--word", default=WORD)
    ap.add_argument("--size", type=int, default=SIZE)
    ap.add_argument("--weight", type=int, default=900)
    a = ap.parse_args()

    faces = []
    for name in ("Tajawal-Regular.ttf", "Tajawal-Black.ttf"):
        path = os.path.join(a.fonts, name)
        if os.path.isfile(path):
            with open(path, "rb") as handle:
                data = "data:font/ttf;base64," + base64.b64encode(handle.read()).decode("ascii")
            weight = 400 if "Regular" in name else 900
            faces.append('@font-face{{font-family:"SceneDisplay";src:url({0});font-weight:{1};}}'.format(data, weight))
    if not faces:
        raise SystemExit("no face files in " + a.fonts)

    html = PAGE.format(facess="<style>" + "".join(faces) + "</style>",
                       word=a.word, word_json=json.dumps(a.word, ensure_ascii=False),
                       size=a.size, weight=a.weight)
    tmp = tempfile.mkdtemp(prefix="shape-check-")
    page = os.path.join(tmp, "shape.html")
    with open(page, "w", encoding="utf-8") as handle:
        handle.write(html)

    chrome = cdp.Chrome(cdp.find_chrome())
    try:
        ws = chrome.tab("file://" + page)
        ws.call("Emulation.setDeviceMetricsOverride",
                {"width": 1400, "height": 620, "deviceScaleFactor": 1, "mobile": False})
        ws.call("Runtime.evaluate", {"expression": "window.DRAWN.then(()=>true)",
                                     "awaitPromise": True})
        shot = ws.call("Page.captureScreenshot",
                       {"format": "png", "clip": {"x": 0, "y": 0, "width": 1400, "height": 620, "scale": 1}},
                       timeout=120)
        with open(a.out, "wb") as handle:
            handle.write(base64.b64decode(shot["data"]))
    finally:
        chrome.close()
    print("shape check: " + os.path.abspath(a.out))


if __name__ == "__main__":
    main()
