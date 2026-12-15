"""Use the same Arabic audio and transcript for each multilingual model."""
import csv
import hashlib
import json
from pathlib import Path
import re
import subprocess
import sys
import tarfile
import time
import unicodedata
import wave
from pipeline_run import Api, seconds


def run(*args):
    subprocess.run(args, check=True)


def norm(text):
    text = ''.join(c for c in unicodedata.normalize('NFKC', text) if not unicodedata.combining(c))
    text = text.translate(str.maketrans('أإآٱى', 'ااااي')).replace('ـ', '')
    return re.findall(r'[^\W_]+', text.lower(), flags=re.UNICODE)


def distance(a, b):
    row = list(range(len(b) + 1))
    for i, word in enumerate(a, 1):
        cur = [i]
        for j, target in enumerate(b, 1):
            cur.append(min(cur[-1] + 1, row[j] + 1, row[j-1] + (word != target)))
        row = cur
    return row[-1]


def fixture(installed, location, reference, archive):
    work = Path(location)
    work.mkdir(parents=True, exist_ok=True)
    ff = str(Path(installed) / 'ffmpeg.exe')
    rows = {}
    with open(reference, encoding='utf-8', newline='') as f:
        for row in csv.reader(f, delimiter='\t'):
            if len(row) >= 7 and re.fullmatch(r'\d+\.wav', row[1]):
                rows[row[1]] = row[2]
    clips, refs, total = [], [], 0.0
    with tarfile.open(archive, 'r:gz') as ta:
        for item in ta:
            key = Path(item.name).name
            if not item.isfile() or key not in rows or item.size > 2_000_000:
                continue
            src = work / f'part-{len(clips):02d}.wav'
            stream = ta.extractfile(item)
            if stream is None:
                continue
            src.write_bytes(stream.read())
            pcm = work / f'pcm-{len(clips):02d}.wav'
            run(ff, '-v', 'error', '-y', '-i', str(src), '-ac', '1', '-ar', '16000', '-c:a', 'pcm_s16le', str(pcm))
            with wave.open(str(pcm)) as part:
                duration = part.getnframes() / part.getframerate()
            if duration < 3 or total + duration > 89:
                continue
            total += duration
            clips.append(pcm)
            refs.append({'source': key, 'text': rows[key], 'seconds': duration})
            if total >= 82:
                break
    assert total >= 82, total
    combined = work / 'speech.wav'
    with wave.open(str(combined), 'wb') as out:
        out.setparams((1, 2, 16000, 0, 'NONE', 'not compressed'))
        for clip in clips:
            with wave.open(str(clip), 'rb') as part:
                out.writeframes(part.readframes(part.getnframes()))
        padding = 90 * 16000 - out.getnframes()
        out.writeframes(b'\0' * padding * 2)
    video = work / 'arabic-90.mp4'
    run(ff, '-v', 'error', '-y', '-f', 'lavfi', '-i', 'color=c=black:s=640x360:r=30', '-i', str(combined),
        '-t', '90', '-c:v', 'libopenh264', '-c:a', 'aac', str(video))
    ref = {'clips': refs, 'clipSeconds': total, 'source': 'https://huggingface.co/datasets/google/fleurs',
           'audioSha256': hashlib.sha256(combined.read_bytes()).hexdigest(),
           'transcript': ' '.join(x['text'] for x in refs)}
    Path('out', 'reference.json').write_text(json.dumps(ref, ensure_ascii=False, indent=2), encoding='utf-8')
    Path('out', 'arabic-90.mp4').write_bytes(video.read_bytes())


def benchmark(installed, location, models):
    work = Path(location)
    video = work / 'arabic-90.mp4'
    ref = json.loads(Path('out', 'reference.json').read_text(encoding='utf-8'))
    measured = seconds(str(Path(installed) / 'ffprobe.exe'), video)
    assert abs(measured - 90) <= .12, measured
    original = norm(ref['transcript'])
    api = Api()
    api.sock.settimeout(20000)
    for spec in models:
        model, _, mode = spec.partition(':')
        run_id = model + ('-' + mode if mode else '')
        workers = int(mode) if mode.isdigit() else 1
        name = run_id + ' QA'
        project = str(work / name)
        api.call('project.create', location=str(work), name=name)
        imported = api.call('media.import', path=project, file=str(video))
        track = api.call('edit.apply', path=project, command={'op': 'addTrack', 'bottom': True})['createdId']
        clip = api.call('edit.apply', path=project, command={'op': 'addClip', 'mediaId': imported['project']['media'][-1]['id'],
                       'trackId': track, 'start': 0})['createdId']
        print(f'starting {run_id}', flush=True)
        started = time.perf_counter()
        opts = {'cpuWorkers': workers} if workers > 1 else {}
        report = api.call('captions.run', path=project, clipId=clip, modelId=model, language='ar', **opts)
        elapsed = time.perf_counter() - started
        text = ' '.join(report['text'])
        heard = norm(text)
        edits = distance(original, heard)
        result = {'model': model, 'run': run_id, 'requestedWorkers': workers, 'sourceSeconds': measured, 'fixtureSha256': ref['audioSha256'],
                  'elapsedSecondsIncludingDownload': elapsed, 'downloaded': report['downloaded'],
                  'sentences': report.get('sentences'), 'captions': report['captions'],
                  'referenceWords': len(original), 'heardWords': len(heard), 'wordEdits': edits,
                  'wordErrorRate': edits / len(original), 'hypothesis': text}
        Path('out', f'{run_id}.json').write_text(json.dumps(result, ensure_ascii=False, indent=2), encoding='utf-8')
        print(json.dumps({k: v for k, v in result.items() if k != 'hypothesis'}), flush=True)


if __name__ == '__main__':
    action, *args = sys.argv[1:]
    if action == 'fixture':
        fixture(*args)
    elif action == 'bench':
        benchmark(args[0], args[1], args[2:])
    else:
        raise ValueError(action)
