"""His five steps, one at a time, with a clock on each.

import, silence cut, colour, captions, export - each asked for through the
app's own loopback API on a project the app created, then the files read back
afterwards. Nothing here reimplements an edit; every number is either a
duration measured around one call or a property of a file on disk.
"""
import json
import os
import subprocess
import sys
import time
from pathlib import Path

from pipeline_run import Api, seconds

source, location, output, installed, tag = sys.argv[1:6]
look = sys.argv[6] if len(sys.argv) > 6 else 'concat.teal-orange'
model = sys.argv[7] if len(sys.argv) > 7 else 'medium-egyptian'
language = sys.argv[8] if len(sys.argv) > 8 else 'ar'

ffprobe = str(Path(installed) / 'ffprobe.exe')
ffmpeg = str(Path(installed) / 'ffmpeg.exe')
Path('out').mkdir(exist_ok=True)

api = Api()
api.sock.settimeout(7200)
location_path = Path(location)
project = location_path / 'Five Steps'
location_path.mkdir(parents=True, exist_ok=True)
if project.exists():
    import shutil
    shutil.rmtree(project)

result = {'tag': tag, 'look': look, 'model': model, 'language': language,
          'source_bytes': Path(source).stat().st_size}

api.call('project.create', location=str(location_path), name=project.name,
         video={'width': 1080, 'height': 1920, 'rateNum': 30, 'rateDen': 1})

# ── 1. import ────────────────────────────────────────────────────────────
started = time.perf_counter()
api.call('media.import', path=str(project), file=source)
view = api.call('project.get', path=str(project))
media = (view.get('project') or {}).get('media') or []
if not media:
    raise RuntimeError('the file did not land in the bin')
track = api.call('edit.apply', path=str(project),
                 command={'op': 'addTrack', 'bottom': True})['createdId']
clip = api.call('edit.apply', path=str(project),
                command={'op': 'addClip', 'mediaId': media[-1]['id'],
                         'trackId': track, 'start': 0})['createdId']
project_view = api.call('project.get', path=str(project)).get('project') or {}
placed = []
for timeline in project_view.get('timelines') or []:
    placed.extend(timeline.get('clips') or [])
fills = [{'op': 'frameClip', 'clipId': piece['id'], 'framing': 'fill', 'at': 0}
         for piece in placed if piece.get('kind') in (None, 'video')]
if fills:
    api.call('edit.apply', path=str(project), command={'op': 'batch', 'commands': fills})
result['import_seconds'] = round(time.perf_counter() - started, 3)
result['source_seconds'] = seconds(ffprobe, source)

# ── 2. silence cut ───────────────────────────────────────────────────────
started = time.perf_counter()
cut = api.call('silence.cut', path=str(project), clipId=clip)
result['silence_seconds_taken'] = round(time.perf_counter() - started, 3)
result['silences'] = cut['count']
result['silence_seconds_removed'] = round(cut['removedSeconds'], 3)
result['seconds_after_cut'] = round(cut['durationAfter'], 3)

# ── 3. colour ────────────────────────────────────────────────────────────
started = time.perf_counter()
api.call('edit.apply', path=str(project),
         command={'op': 'updateClip', 'clipId': clip,
                  'patch': {'filters': [{'id': look, 'params': {}, 'enabled': True}]}})
result['colour_seconds_taken'] = round(time.perf_counter() - started, 3)

# ── 4. captions ──────────────────────────────────────────────────────────
started = time.perf_counter()
# The app asks before it transcribes Arabic, because the words it hears
# there are not reliable yet. This is the caller saying it has been told.
captions = api.call('captions.run', path=str(project), clipId=clip,
                    modelId=model, language=language, confirmArabic=True)
result['captions_seconds_taken'] = round(time.perf_counter() - started, 3)
result['captions_model'] = captions['model']
result['captions_model_downloaded'] = captions['downloaded']
result['caption_segments'] = captions['captions']
result['caption_lines'] = captions['text']

# ── 5. export ────────────────────────────────────────────────────────────
started = time.perf_counter()
started_job = api.call('export.run', path=str(project), output=output,
                       crf=23, preset='veryfast', width=1080, height=1920)
job = started_job['job'] if isinstance(started_job, dict) else ''
deadline = time.time() + 7200
while time.time() < deadline:
    status = api.call('export.status', job=job)
    state = (status or {}).get('state')
    if state == 'done':
        break
    if state in ('failed', 'cancelled'):
        raise RuntimeError(f"export {state}: {(status or {}).get('error')}")
    time.sleep(2)
else:
    raise RuntimeError('the export never finished')
result['export_seconds_taken'] = round(time.perf_counter() - started, 3)

probe = json.loads(subprocess.check_output(
    [ffprobe, '-v', 'error', '-show_entries',
     'format=duration,size:stream=codec_type,codec_name,width,height,avg_frame_rate,channels',
     '-of', 'json', output], text=True))
decode = subprocess.run([ffmpeg, '-v', 'error', '-i', output, '-f', 'null', '-'],
                        capture_output=True, text=True)
result['output'] = {
    'bytes': Path(output).stat().st_size,
    'seconds': round(float(probe['format']['duration']), 3),
    'streams': [{k: s.get(k) for k in ('codec_type', 'codec_name', 'width', 'height',
                                       'avg_frame_rate', 'channels')}
                for s in probe['streams']],
    'decode_exit': decode.returncode,
    'decode_errors': decode.stderr.strip().splitlines()[:5],
}


def stats(path, at):
    """Mean luma, chroma, saturation and hue over one frame, by ffmpeg."""
    done = subprocess.run(
        [ffmpeg, '-v', 'error', '-ss', str(at), '-i', path, '-frames:v', '1',
         '-vf', 'signalstats,metadata=print:file=-', '-f', 'null', '-'],
        capture_output=True, text=True)
    out = {}
    for line in (done.stdout or '').splitlines():
        if 'lavfi.signalstats.' in line and '=' in line:
            key, value = line.rsplit('=', 1)
            out[key.rsplit('.', 1)[-1]] = float(value)
    return out


at = round(min(result['source_seconds'], result['output']['seconds']) / 3, 2)
before, after = stats(source, at), stats(output, at)
keys = ('YAVG', 'UAVG', 'VAVG', 'SATAVG', 'HUEAVG')
result['picture'] = {
    'at_seconds': at,
    'source': {k: before.get(k) for k in keys},
    'output': {k: after.get(k) for k in keys},
    'shift': {k: round((after.get(k) or 0) - (before.get(k) or 0), 2) for k in keys},
}

Path(f'out/five-{tag}.json').write_text(json.dumps(result, indent=2), encoding='utf-8')
print(json.dumps({k: v for k, v in result.items() if k != 'caption_lines'}, indent=2))
