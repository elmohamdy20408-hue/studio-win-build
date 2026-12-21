"""Measure an open CTranslate2 Whisper model on the app's own ArzEn fixture.

Same audio, same reference transcript, same normalisation and word-edit
distance as arabic_caption_bench.py, so the number sits beside the app's own
models. CTranslate2 is what faster-whisper runs; a model measured here is a
candidate, not yet a model the app can load - whisper.cpp wants ggml.

Usage: python3 open_asr_bench.py <installed-dir> <work-dir> <model> [model...]
"""
import json
import re
import sys
import time
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))

from arabic_caption_bench import distance, egyptian_fixture, norm  # noqa: E402

installed, location, models = sys.argv[1], sys.argv[2], sys.argv[3:]
work = Path(location)
out = Path('out')
out.mkdir(exist_ok=True)

# The fixture writes out/reference.json and <work>/speech.wav, the same files
# the app's own benchmark scores against.
if not Path('out', 'reference.json').exists():
    egyptian_fixture(installed, location)
ref = json.loads(Path('out', 'reference.json').read_text(encoding='utf-8'))
original = norm(ref['transcript'])
audio = str(work / 'speech.wav')

from faster_whisper import WhisperModel  # noqa: E402

for spec in models:
    started = time.time()
    try:
        model = WhisperModel(spec, device='cpu', compute_type='int8')
        segments, info = model.transcribe(audio, language='ar', beam_size=1,
                                          vad_filter=False, condition_on_previous_text=False)
        text = ' '.join(segment.text for segment in segments).strip()
    except Exception as error:
        row = {'model': spec, 'error': f'{type(error).__name__}: {error}'}
        print(json.dumps(row, ensure_ascii=False), flush=True)
        (out / (re.sub(r'[^A-Za-z0-9]+', '_', spec) + '.json')).write_text(
            json.dumps(row, ensure_ascii=False, indent=2), encoding='utf-8')
        continue
    heard = norm(text)
    edits = distance(original, heard)
    row = {'model': spec, 'seconds': round(time.time() - started, 1),
           'languageDetected': getattr(info, 'language', None),
           'referenceWords': len(original), 'heardWords': len(heard), 'wordEdits': edits,
           'wordErrorRate': round(edits / len(original), 4), 'hypothesis': text}
    (out / (re.sub(r'[^A-Za-z0-9]+', '_', spec) + '.json')).write_text(
        json.dumps(row, ensure_ascii=False, indent=2), encoding='utf-8')
    print(json.dumps({k: v for k, v in row.items() if k != 'hypothesis'}, ensure_ascii=False), flush=True)
