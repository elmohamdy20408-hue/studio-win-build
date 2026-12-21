import json

# ── imports in the window ─────────────────────────────────────────────────
path = 'crates/concat/src/host.rs'
text = open(path).read()
old = "use concat_host::playback::{Playback, PlaybackEvents};"
new = "use concat_host::playback::{Playback, PlaybackEvents, PlaybackFault};"
assert text.count(old) == 1
text = text.replace(old, new)
old = "use crate::gpu::Gpu;"
new = "use crate::gpu::Gpu;\nuse crate::i18n;"
assert text.count(old) == 1
text = text.replace(old, new)
open(path, 'w').write(text)

# ── the four sentences, in both languages ─────────────────────────────────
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
    data = json.load(open(locale, encoding='utf-8'))
    for key, pair in keys.items():
        data[key] = pair[index]
    ordered = dict(sorted(data.items()))
    with open(locale, 'w', encoding='utf-8') as handle:
        json.dump(ordered, handle, ensure_ascii=False, indent=2)
        handle.write('\n')
    print(name, 'keys:', len(ordered))
