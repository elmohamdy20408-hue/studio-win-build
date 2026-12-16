"""One full pass of the edit pipeline over a clip of a given shape.

Nothing here changes the program: it creates a project at the frame rate
asked for, imports the clip, cuts the silence with the settings asked for,
puts a look on it and exports it, then records what came out.
"""
import json
import subprocess
import sys
import time
from pathlib import Path

from pipeline_run import Api, seconds

source, location, installed, requested, rate, tag = sys.argv[1:7]
min_silence = sys.argv[7] if len(sys.argv) > 7 else ''
folder = Path(location) / tag
folder.mkdir(parents=True, exist_ok=True)
project = str(folder / 'Take')
ffprobe = str(Path(installed) / 'ffprobe.exe')

def probe(path):
    return json.loads(subprocess.check_output(
        [ffprobe, '-v', 'error', '-show_entries',
         'format=duration:stream=codec_type,codec_name,width,height,avg_frame_rate,channels,sample_rate',
         '-of', 'json', path], text=True))

before = seconds(ffprobe, source)
assert abs(before - int(requested)) <= .15, (before, requested)
out = Path('out')
out.mkdir(exist_ok=True)
(out / f'source-{tag}.json').write_text(json.dumps(probe(source), indent=2), encoding='utf-8')

api = Api()
steps = {}
start = time.perf_counter()
step = start
if rate == 'media':
    # A project made from the clip: the app's own rule decides the frame and
    # the rate, which is what a file dropped on the window does.
    api.call('project.create', location=str(folder), name='Take', media=source)
else:
    api.call('project.create', location=str(folder), name='Take',
             video={'width': 1080, 'height': 1920, 'rateNum': int(rate), 'rateDen': 1})
settings = api.call('project.get', path=project)['project']['settings']
media = api.call('media.import', path=project, file=source)['project']['media'][-1]['id']
track = api.call('edit.apply', path=project,
                 command={'op': 'addTrack', 'bottom': True})['createdId']
clip = api.call('edit.apply', path=project,
                command={'op': 'addClip', 'mediaId': media, 'trackId': track, 'start': 0})['createdId']
api.call('edit.apply', path=project,
         command={'op': 'frameClip', 'clipId': clip, 'framing': 'fill', 'at': 0})
steps['import'] = round(time.perf_counter() - step, 3)
step = time.perf_counter()
ask = {'path': project, 'clipId': clip}
if min_silence:
    ask['minSilence'] = float(min_silence)
cut = api.call('silence.cut', **ask)
steps['silenceCut'] = round(time.perf_counter() - step, 3)
step = time.perf_counter()
state = api.call('project.get', path=project)['project']
clips = [item for timeline in state['timelines'] for item in timeline['clips']
         if item.get('kind', 'video') == 'video']
assert clips, 'no video left to export'
api.call('edit.apply', path=project, command={'op': 'batch', 'commands': [
    {'op': 'updateClip', 'clipId': item['id'],
     'patch': {'filters': [{'id': 'concat.teal-orange', 'params': {}, 'enabled': True}]}}
    for item in clips]})
steps['colour'] = round(time.perf_counter() - step, 3)
film = str(Path(project) / 'film.mp4')
step = time.perf_counter()
job = api.call('export.run', path=project, output=film, width=1080, height=1920,
               codec='h264', crf=23, preset='veryfast')['job']
for _ in range(14400):
    state = api.call('export.status', job=job)
    if state['state'] == 'done':
        break
    if state['state'] != 'running':
        raise RuntimeError(state)
    time.sleep(1)
else:
    raise TimeoutError('export did not finish')
steps['export'] = round(time.perf_counter() - step, 3)
total = round(time.perf_counter() - start, 3)

after = probe(film)
report = {
    'tag': tag, 'asked': rate,
    'project': {k: settings.get(k) for k in ('width', 'height', 'rateNum', 'rateDen')},
    'projectRate': int(rate) if rate != 'media' else round(settings.get('rateNum', 0) / max(settings.get('rateDen', 1), 1), 3),
    'minSilence': cut.get('minSilence'),
    'thresholdDb': cut.get('thresholdDb'), 'padding': cut.get('padding'),
    'sourceSeconds': before, 'outputSeconds': float(after['format']['duration']),
    'silences': cut.get('count'), 'silenceSecondsRemoved': cut.get('removedSeconds'),
    'spans': cut.get('spans'), 'durationBefore': cut.get('durationBefore'),
    'durationAfter': cut.get('durationAfter'),
    'outputStreams': [{k: s.get(k) for k in ('codec_type', 'codec_name', 'width', 'height',
                                             'avg_frame_rate', 'channels', 'sample_rate')}
                      for s in after['streams']],
    'stepSeconds': steps, 'totalSeconds': total,
}
(out / f'report-{tag}.json').write_text(json.dumps(report, indent=2), encoding='utf-8')
print(json.dumps(report, indent=2))
