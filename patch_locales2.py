import json
import re

keys = {
    'playback.decodeFailed': (
        'تعذّر فكّ صوت الملف {0}: {1}',
        'audio decode failed for {0}: {1}',
    ),
    'playback.streamFailed': (
        'مسار الصوت وقف؛ جارٍ إعادة تشغيله',
        'audio stream failed; rebuilding',
    ),
    'playback.noOutput': (
        'لا يوجد مخرج صوت متاح: {0}؛ سيواصل المحاولة',
        'no audio output available: {0}; will keep trying',
    ),
    'playback.streamError': (
        'خطأ في مسار الصوت: {0}',
        'audio stream error: {0}',
    ),
}

for name, index in (('ar.json', 0), ('en.json', 1)):
    locale = f'crates/concat/locales/{name}'
    text = open(locale, encoding='utf-8').read()
    data = json.loads(text)
    missing = [key for key in keys if key not in data]
    if not missing:
        print(name, 'already has the keys')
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
    json.loads(text)          # must still parse
    open(locale, 'w', encoding='utf-8').write(text)
    print(name, 'added', len(missing))
