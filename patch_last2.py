import json
import pathlib
import re

ui = pathlib.Path('crates/concat/ui')

# ── anatomy: the two paragraphs the first pass left ──────────────────────
p = ui / 'dialogs/anatomy-library.slint'
t = p.read_text()
longs = re.findall(r'text: "(Educational references[^"]*|Fixed views[^"]*)"', t)
assert len(longs) == 2, longs
intro, caveat = longs
assert t.count(f'text: "{intro}"') == 1
assert t.count(f'text: "{caveat}"') == 1
t = t.replace(f'text: "{intro}"', 'text: I18n.t("anatomy.intro")')
t = t.replace(f'text: "{caveat}"', 'text: I18n.t("anatomy.caveat")')
p.write_text(t)
print('anatomy paragraphs', len(longs))

# ── the effects panel: five labels and the section names ─────────────────
p = ui / 'demo/effects-panel.slint'
t = p.read_text()
if 'i18n.slint' not in t:
    t = 'import { I18n } from "../i18n.slint";\n' + t
pairs = [
    ('label: "Remove " + root.name;', 'label: I18n.t("effects.remove") + " " + root.name;'),
    ('title: "Effects";', 'title: I18n.t("effects.title");'),
    ('title: "Animation";', 'title: I18n.t("effects.animation");'),
    ('title: "Transition";', 'title: I18n.t("effects.transition");'),
    ('title: "Mask";', 'title: I18n.t("effects.mask");'),
    ('title: "Audio";', 'title: I18n.t("common.audio");'),
    ('label: "Volume";', 'label: I18n.t("effects.volume");'),
    ('label: "Mute";', 'label: I18n.t("effects.mute");'),
    ('label: "Solo";', 'label: I18n.t("effects.solo");'),
    ('title: "Audio effects";', 'title: I18n.t("effects.audioEffects");'),
]
for old, new in pairs:
    assert t.count(old) == 1, old
    t = t.replace(old, new)
count = t.count('label: "Add effect";')
t = t.replace('label: "Add effect";', 'label: I18n.t("effects.addEffect");')
print('add effect labels', count)
count_fx = t.count('label: "FX";')
t = t.replace('label: "FX";', 'label: I18n.t("effects.fx");')
print('fx labels', count_fx)
p.write_text(t)

keys = {
    'anatomy.title': ('Elmohamdy Studio | مراجع التشريح', 'Elmohamdy Studio | Anatomy references'),
    'anatomy.note': ('١٦ مرجع ثابت', '16 static references'),
    'anatomy.heading': ('مراجع تعليمية، مش تتبّع للجسم', 'Educational references, not body tracking'),
    'anatomy.importItem': ('استيراد: {0}', 'Import: {0}'),
    'effects.title': ('المؤثرات', 'Effects'),
    'effects.addEffect': ('ضيف مؤثر', 'Add effect'),
    'effects.remove': ('شيل', 'Remove'),
    'effects.fx': ('مؤثر', 'FX'),
    'effects.animation': ('حركة', 'Animation'),
    'effects.transition': ('انتقال', 'Transition'),
    'effects.mask': ('قناع', 'Mask'),
    'effects.volume': ('الصوت', 'Volume'),
    'effects.mute': ('كتم', 'Mute'),
    'effects.solo': ('لوحده', 'Solo'),
    'effects.audioEffects': ('مؤثرات صوتية', 'Audio effects'),
}
for name, index in (('ar.json', 0), ('en.json', 1)):
    locale = f'crates/concat/locales/{name}'
    text = open(locale, encoding='utf-8').read()
    data = json.loads(text)
    missing = [k for k in keys if k not in data]
    additions = ',\n'.join(
        f'  {json.dumps(k)}: {json.dumps(keys[k][index], ensure_ascii=False)}' for k in missing)
    end = text.rstrip().rfind('}')
    before = text[:end].rstrip()
    if not before.endswith(','):
        before += ','
    text = before + '\n' + additions + '\n}\n'
    json.loads(text)
    open(locale, 'w', encoding='utf-8').write(text)
    print(name, 'added', len(missing))
print('INTRO', intro[:80])
print('CAVEAT', caveat[:80])
