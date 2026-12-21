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


def egyptian_fixture(installed, location):
    from urllib.request import Request, urlopen
    work = Path(location)
    work.mkdir(parents=True, exist_ok=True)
    ff = str(Path(installed) / 'ffmpeg.exe')
    revision = 'b0ae14b4b8fbd209bbadf2cb94dd56fe0b648d45'
    base = ('https://huggingface.co/datasets/marioraafat10/arzen-clean/resolve/'
            + revision + '/test/')
    def fetch(url):
        with urlopen(Request(url, headers={'User-Agent': 'Elmohamdy-Studio-ASR-QA/1'}), timeout=30) as stream:
            return stream.read(4_000_000)
    metadata = list(csv.DictReader(fetch(base + 'metadata.csv').decode('utf-8-sig').splitlines()))
    conversation = 'C03-R04-S04'
    rows = sorted((r for r in metadata if r['recording'] == conversation and r['role'] == 'participant'),
                  key=lambda r: float(r['start']))
    refs = []
    combined = work / 'speech.wav'
    with wave.open(str(combined), 'wb') as audio:
        audio.setparams((1, 2, 16000, 0, 'NONE', 'not compressed'))
        for row in rows:
            name = row['file_name']
            if not re.fullmatch(r'audio/[A-Za-z0-9_-]+[.]flac', name):
                continue
            tmp = work / 'piece.flac'
            tmp.write_bytes(fetch(base + name))
            pcm = work / 'piece.wav'
            run(ff, '-v', 'error', '-y', '-i', str(tmp), '-ac', '1', '-ar', '16000', '-c:a', 'pcm_s16le', str(pcm))
            with wave.open(str(pcm)) as piece:
                frames = piece.getnframes()
                if audio.getnframes() + frames > 90 * 16000:
                    break
                audio.writeframes(piece.readframes(frames))
            refs.append({'source': name, 'start': row['start'], 'text': row['text'], 'codeswitched': row['has_codeswitch']})
            if audio.getnframes() >= 85 * 16000:
                break
        total = audio.getnframes() / 16000
        assert total > 80, total
        audio.writeframes(b'\0' * (90 * 16000 - audio.getnframes()) * 2)
    video = work / 'arabic-90.mp4'
    run(ff, '-v', 'error', '-y', '-f', 'lavfi', '-i', 'color=c=black:s=640x360:r=30', '-i', str(combined),
        '-t', '90', '-c:v', 'libopenh264', '-c:a', 'aac', str(video))
    reference = {'source': 'https://huggingface.co/datasets/marioraafat10/arzen-clean', 'revision': revision,
                 'recording': conversation, 'license': 'CC BY-SA 4.0', 'clipSeconds': total, 'clips': refs,
                 'audioSha256': hashlib.sha256(combined.read_bytes()).hexdigest(),
                 'transcript': ' '.join(r['text'] for r in refs)}
    Path('out', 'reference.json').write_text(json.dumps(reference, ensure_ascii=False, indent=2), encoding='utf-8')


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
        # confirmArabic: the gate refuses Arabic on purpose, and this
        # benchmark exists to measure what the transcription would be if it
        # did not. Without the confirmation every run stops at the refusal
        # and there is no number to improve.
        report = api.call('captions.run', path=project, clipId=clip, modelId=model, language='ar',
                          confirmArabic=True, **opts)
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


def gate(installed, location):
    """What the Arabic caption gate does, measured: it refuses, it marks, it
    carries on without captions."""
    work = Path(location)
    video = work / 'arabic-90.mp4'
    api = Api()
    api.sock.settimeout(20000)
    name = 'gate QA'
    project = str(work / name)
    api.call('project.create', location=str(work), name=name)
    imported = api.call('media.import', path=project, file=str(video))
    track = api.call('edit.apply', path=project, command={'op': 'addTrack', 'bottom': True})['createdId']
    clip = api.call('edit.apply', path=project, command={'op': 'addClip',
                    'mediaId': imported['project']['media'][-1]['id'], 'trackId': track, 'start': 0})['createdId']
    def clip_count():
        view = api.call('project.get', path=project)
        view = view.get('project', view)
        active = view.get('active', view)
        return len(active.get('clips') or [])

    before = clip_count()

    asked = api.call('captions.run', allow_error=True, path=project, clipId=clip, modelId='small', language='ar')
    code = asked.get('error', {}).get('code')
    message = asked.get('error', {}).get('message', '')
    after = clip_count()
    refused = {'code': code, 'message': message, 'clipsBefore': before, 'clipsAfter': after}
    print('refused:', json.dumps(refused, ensure_ascii=False), flush=True)

    confirmed = api.call('captions.run', path=project, clipId=clip, modelId='small', language='ar', confirmArabic=True)
    print('confirmed:', json.dumps({'captions': confirmed['captions'], 'needsReview': confirmed.get('needsReview'),
                                    'language': confirmed.get('language')}, ensure_ascii=False), flush=True)

    spec = {'source': str(video), 'location': str(work), 'width': 1080, 'height': 1920,
            'look': 'concat.teal-orange', 'language': 'ar', 'captions': False}
    quiet = api.call('pipeline.run', **spec)
    print('no captions:', json.dumps({'captions': quiet['captions'], 'needReview': quiet.get('captionsNeedReview'),
                                      'output': quiet['output'], 'minutesOut': quiet['minutesOut']}, ensure_ascii=False), flush=True)

    verdict = {
        'refusedWithCode': code,
        'nothingWritten': after == before,
        'confirmedWroteCaptions': confirmed['captions'] > 0,
        'confirmedMarkedReview': bool(confirmed.get('needsReview')),
        'quietPipelineRan': quiet['captions'] == 0 and not quiet.get('captionsNeedReview'),
    }
    Path('out', 'gate.json').write_text(json.dumps(verdict, ensure_ascii=False, indent=2), encoding='utf-8')
    print('verdict:', json.dumps(verdict), flush=True)
    if not (verdict['nothingWritten'] and verdict['confirmedWroteCaptions'] and verdict['confirmedMarkedReview'] and verdict['quietPipelineRan']):
        raise SystemExit('the gate did not hold')


if __name__ == '__main__':
    action, *args = sys.argv[1:]
    if action == 'fixture':
        fixture(*args)
    elif action == 'gate':
        gate(*args)
    elif action == 'egyptian':
        egyptian_fixture(*args)
    elif action == 'bench':
        benchmark(args[0], args[1], args[2:])
    else:
        raise ValueError(action)
