import json
import pathlib

# (file, line, key) - the line must still read notify(&error, true) there.
sites = [
    ('crates/concat/src/lib.rs', 926, 'paperCut.failed'),
    ('crates/concat/src/lib.rs', 935, 'paperCut.failed'),
    ('crates/concat/src/lib.rs', 3140, 'project.openFailed'),
    ('crates/concat/src/panes/captions.rs', 247, 'captions.failed'),
    ('crates/concat/src/panes/settings.rs', 447, 'platform.linkFailed'),
    ('crates/concat/src/panes/settings.rs', 484, 'settings.failed'),
    ('crates/concat/src/panes/settings.rs', 526, 'settings.failed'),
    ('crates/concat/src/panes/settings.rs', 763, 'settings.failed'),
    ('crates/concat/src/panes/sounds.rs', 289, 'sounds.failed'),
    ('crates/concat/src/panes/sounds.rs', 565, 'sounds.failed'),
    ('crates/concat/src/panes/speech.rs', 342, 'speech.failed'),
    ('crates/concat/src/panes/speech.rs', 364, 'speech.failed'),
    ('crates/concat/src/panes/speech.rs', 399, 'speech.failed'),
    ('crates/concat/src/panes/speech.rs', 520, 'speech.failed'),
    ('crates/concat/src/panes/start.rs', 328, 'project.openFailed'),
    ('crates/concat/src/panes/start.rs', 333, 'project.forgetFailed'),
    ('crates/concat/src/panes/start.rs', 339, 'platform.revealFailed'),
    ('crates/concat/src/studio/consolidate.rs', 87, 'consolidate.failed'),
    ('crates/concat/src/studio/consolidate.rs', 94, 'consolidate.failed'),
    ('crates/concat/src/studio/edit.rs', 361, 'edit.failed'),
    ('crates/concat/src/studio/edit.rs', 385, 'edit.failed'),
    ('crates/concat/src/studio/menus.rs', 463, 'menus.failed'),
    ('crates/concat/src/studio/menus.rs', 480, 'menus.failed'),
    ('crates/concat/src/studio/menus.rs', 487, 'menus.failed'),
    ('crates/concat/src/studio/speech.rs', 252, 'speech.failed'),
]

by_file = {}
for path, number, key in sites:
    by_file.setdefault(path, []).append((number, key))

changed = 0
for path, edits in by_file.items():
    lines = pathlib.Path(path).read_text(errors='replace').split('\n')
    for number, key in edits:
        index = number - 1
        line = lines[index]
        assert 'notify(&error, true)' in line, (path, number, line)
        lines[index] = line.replace(
            'notify(&error, true)',
            f'notify(&tf("{key}", &[&error]), true)',
        )
        changed += 1
    pathlib.Path(path).write_text('\n'.join(lines))
print('wrapped', changed, 'sites')

keys = {
    'paperCut.failed': ('ما اتعملش القطع: {0}', 'That cut did not work: {0}'),
    'project.openFailed': ('ما قدرناش نفتح المشروع: {0}', 'Could not open the project: {0}'),
    'project.forgetFailed': (
        'ما قدرناش نشيل المشروع من القائمة: {0}',
        'Could not remove it from the list: {0}',
    ),
    'platform.linkFailed': ('ما قدرناش نفتح الرابط: {0}', 'Could not open the link: {0}'),
    'platform.revealFailed': (
        'ما قدرناش نفتح مكان الملف: {0}',
        'Could not open that location: {0}',
    ),
    'settings.failed': ('ما اتحفظش الإعداد: {0}', 'That setting did not save: {0}'),
    'sounds.failed': ('ما نجحتش العملية على الصوت: {0}', 'That sound action did not work: {0}'),
    'speech.failed': (
        'ما نجحتش العملية على الصوت المولَّد: {0}',
        'That voice action did not work: {0}',
    ),
    'captions.failed': ('ما نجحتش الكتابة: {0}', 'That caption action did not work: {0}'),
    'consolidate.failed': ('ما نجحش التجميع: {0}', 'That consolidation did not work: {0}'),
    'edit.failed': ('ما نجحش التعديل: {0}', 'That edit did not work: {0}'),
    'menus.failed': ('ما نجحش الأمر: {0}', 'That command did not work: {0}'),
}

for name, index in (('ar.json', 0), ('en.json', 1)):
    locale = f'crates/concat/locales/{name}'
    text = open(locale, encoding='utf-8').read()
    data = json.loads(text)
    missing = [key for key in keys if key not in data]
    if not missing:
        print(name, 'nothing to add')
        continue
    additions = ',\n'.join(
        f'  {json.dumps(key)}: {json.dumps(keys[key][index], ensure_ascii=False)}'
        for key in missing
    )
    end = text.rstrip().rfind('}')
    before = text[:end].rstrip()
    if not before.endswith(','):
        before += ','
    text = before + '\n' + additions + '\n}\n'
    json.loads(text)
    open(locale, 'w', encoding='utf-8').write(text)
    print(name, 'added', len(missing))
