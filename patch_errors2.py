import json
import pathlib

replacements = [
    (
        'crates/concat/src/lib.rs',
        'Err(error) => state.notify(&format!("Anatomy import failed: {error}"), true),',
        'Err(error) => state.notify(&tf("anatomy.importFailed", &[&error]), true),',
    ),
    (
        'crates/concat/src/studio/project_files.rs',
        'Ok(count) => self.notify(&format!("Cleared {count} cache files"), false),',
        'Ok(count) => self.notify(&tf("studio.cacheCleared", &[&count]), false),',
    ),
    (
        'crates/concat/src/studio/project_files.rs',
        'Err(error) => self.notify(&format!("Cache clear failed: {error}"), true),',
        'Err(error) => self.notify(&tf("studio.cacheClearFailed", &[&error]), true),',
    ),
]

for path, old, new in replacements:
    text = pathlib.Path(path).read_text(errors='replace')
    assert text.count(old) == 1, (path, old[:50])
    pathlib.Path(path).write_text(text.replace(old, new))
print('replaced', len(replacements))

keys = {
    'anatomy.importFailed': ('ما نجحش استيراد التشريح: {0}', 'The anatomy import failed: {0}'),
    'studio.cacheCleared': ('اتمسح {0} ملف من الكاش', 'Cleared {0} cache files'),
    'studio.cacheClearFailed': ('ما نجحش مسح الكاش: {0}', 'The cache clear failed: {0}'),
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
