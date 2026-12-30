#!/usr/bin/env python3
"""Word error rate for a set of decode variants, on one fixed take.

Same audio, same reference transcript, same normalisation and same
word-edit distance as the numbers in the studio todo (medium-egyptian
54.8% on this take), so a row that beats the baseline is a real gain and
a row that does not is dropped.

Usage:
  ASR_MODEL=nabbra/whisper-medium-egyptian-arabic-ct2 \
  python accuracy.py TAKE.wav REFERENCE.json CONFIGS.json

CONFIGS.json is a list of {"label": str, "kwargs": {...}} objects; each
kwargs is passed straight to faster-whisper's transcribe(). Writes
accuracy.json beside the log and prints one line per variant, the
baseline row included, then the best row.
"""
import json
import os
import re
import sys
import time
import unicodedata
import wave
from pathlib import Path

import numpy as np
from faster_whisper import WhisperModel


def load_take(path):
    """The take as the samples the model wants: 16 kHz mono float32.

    Read here rather than through PyAV, which faster-whisper uses for
    containers: one pinned decoder version is one more thing to get
    wrong on a runner, and a wav needs no decoder at all.
    """
    with wave.open(path, 'rb') as fh:
        channels = fh.getnchannels()
        width = fh.getsampwidth()
        rate = fh.getframerate()
        raw = fh.readframes(fh.getnframes())
    if (channels, width, rate) != (1, 2, 16000):
        raise SystemExit(f'the take must be 16 kHz mono 16-bit; it is {rate} Hz, '
                         f'{channels} channel(s), {width * 8}-bit')
    return np.frombuffer(raw, dtype='<i2').astype('float32') / 32768.0


def norm(text):
    """The comparison's normalisation: no diacritics, one alef, no tatweel,
    lower-cased, words only. Punctuation and vocalisation are not errors."""
    text = ''.join(c for c in unicodedata.normalize('NFKC', text) if not unicodedata.combining(c))
    text = text.translate(str.maketrans('أإآٱى', 'ااااي')).replace('ـ', '')
    return re.findall(r'[^\W_]+', text.lower(), flags=re.UNICODE)


def distance(a, b):
    """Word edits between the reference and what was heard."""
    row = list(range(len(b) + 1))
    for i, word in enumerate(a, 1):
        cur = [i]
        for j, target in enumerate(b, 1):
            cur.append(min(cur[-1] + 1, row[j] + 1, row[j - 1] + (word != target)))
        row = cur
    return row[-1]


def main():
    take, reference, configs_path = sys.argv[1:4]
    model_id = os.environ.get('ASR_MODEL', 'nabbra/whisper-medium-egyptian-arabic-ct2')
    samples = load_take(take)
    ref = json.loads(Path(reference).read_text(encoding='utf-8'))
    original = norm(ref['transcript'])
    configs = json.loads(Path(configs_path).read_text(encoding='utf-8'))

    print(f'model: {model_id}')
    print(f'take: {take} ({len(samples) / 16000:.2f} s of samples), '
          f'reference {len(original)} words')
    started = time.time()
    model = WhisperModel(model_id, device='cpu', compute_type='int8')
    print(f'model loaded in {time.time() - started:.1f} s')

    rows = []
    for config in configs:
        label = config['label']
        kwargs = dict(config.get('kwargs', {}))
        began = time.time()
        segments, info = model.transcribe(samples, language='ar', **kwargs)
        text = ' '.join(segment.text for segment in segments).strip()
        heard = norm(text)
        edits = distance(original, heard)
        row = {
            'label': label,
            'kwargs': kwargs,
            'seconds': round(time.time() - began, 1),
            'referenceWords': len(original),
            'heardWords': len(heard),
            'wordEdits': edits,
            'wordErrorRate': round(edits / len(original), 4),
            'hypothesis': text,
        }
        rows.append(row)
        print(f'{label}: {row["wordErrorRate"] * 100:.1f}% '
              f'({edits} edits / {len(original)} words, {len(heard)} heard, '
              f'{row["seconds"]} s)', flush=True)

    out = Path('work/accuracy.json')
    out.parent.mkdir(parents=True, exist_ok=True)
    out.write_text(json.dumps({'model': model_id, 'take': take, 'rows': rows},
                              ensure_ascii=False, indent=2), encoding='utf-8')
    best = min(rows, key=lambda row: row['wordErrorRate'])
    print(f'best: {best["label"]} at {best["wordErrorRate"] * 100:.1f}%')


if __name__ == '__main__':
    main()
