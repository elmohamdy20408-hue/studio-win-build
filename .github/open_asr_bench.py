import json
import re
import sys
import time
import urllib.request
import wave
from pathlib import Path

sys.path.insert(0, str(Path(__file__).parent))

from arabic_caption_bench import distance, egyptian_fixture, norm  # noqa: E402

installed, location, models = sys.argv[1], sys.argv[2], sys.argv[3:]
work = Path(location)
out = Path('out')
out.mkdir(exist_ok=True)

if not Path('out', 'reference.json').exists():
    egyptian_fixture(installed, location)
ref = json.loads(Path('out', 'reference.json').read_text(encoding='utf-8'))
original = norm(ref['transcript'])


def samples(path):
    """The fixture's audio, read here rather than by faster-whisper.

    faster-whisper decodes a file path with PyAV, and the PyAV a fresh install
    brings calls av.open(metadata_errors=...), which that release of PyAV no
    longer takes: every transcription died on the keyword. The fixture is a
    plain 16 kHz mono WAV, so it is read with the standard library and handed
    over as the float samples the model wants.
    """
    import numpy as np
    with wave.open(str(path)) as wav:
        assert wav.getframerate() == 16000 and wav.getnchannels() == 1, 'fixture is 16 kHz mono'
        raw = wav.readframes(wav.getnframes())
    return np.frombuffer(raw, dtype='<i2').astype('float32') / 32768.0


audio = samples(work / 'speech.wav')

FILES = ['model.bin', 'config.json', 'tokenizer.json', 'vocabulary.json',
         'vocabulary.txt', 'preprocessor_config.json', 'tokenizer_config.json']


def local_copy(spec):
    """The model's files, fetched by URL into a folder of their own.

    Not through huggingface_hub: the runner's copy of it is newer than
    faster-whisper's download path and every load dies on a keyword it does
    not know (`metadata_errors`). Six plain files and a directory path is a
    download this script can do itself.
    """
    folder = work / ('model-' + re.sub(r'[^A-Za-z0-9]+', '-', spec))
    folder.mkdir(parents=True, exist_ok=True)
    for name in FILES:
        target = folder / name
        if target.exists() and target.stat().st_size > 0:
            continue
        url = f'https://huggingface.co/{spec}/resolve/main/{name}'
        try:
            with urllib.request.urlopen(url, timeout=120) as stream:
                target.write_bytes(stream.read())
        except Exception:
            # Not every repository carries every name: the tokenizer file may
            # be tokenizer.json or vocabulary.json, and a 404 on an optional
            # one is not a failure. Only the weights and the config are
            # required.
            if name in ('model.bin', 'config.json'):
                raise
            continue
    return str(folder)


from faster_whisper import WhisperModel  # noqa: E402

for spec in models:
    started = time.time()
    try:
        source = local_copy(spec) if '/' in spec else spec
        model = WhisperModel(source, device='cpu', compute_type='int8')
        segments, info = model.transcribe(audio, language='ar', beam_size=1,
                                          vad_filter=False, condition_on_previous_text=False)
        text = ' '.join(segment.text for segment in segments).strip()
    except Exception as error:
        import traceback
        traceback.print_exc()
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
