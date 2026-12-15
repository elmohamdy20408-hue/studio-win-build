"""Time the installed edit steps, without calling any speech method."""
import json
from pathlib import Path
import shutil
import subprocess
import sys
import time
from pipeline_run import Api, seconds

source, location, installed, requested = sys.argv[1:]
folder = Path(location)
folder.mkdir(parents=True, exist_ok=True)
project = str(folder / 'CPU Cut Test')
ffprobe = str(Path(installed) / 'ffprobe.exe')
before = seconds(ffprobe, source)
assert abs(before - int(requested)) <= .15, (before, requested)
api = Api()
look = 'concat.teal-orange'
steps = {}
start = time.perf_counter()
step = start
api.call('project.create', location=str(folder), name='CPU Cut Test',
         video={'width': 1080, 'height': 1920, 'rateNum': 30, 'rateDen': 1})
imported = api.call('media.import', path=project, file=source)
media = imported['project']['media'][-1]['id']
track = api.call('edit.apply', path=project,
                 command={'op': 'addTrack', 'bottom': True})['createdId']
clip = api.call('edit.apply', path=project,
                command={'op': 'addClip', 'mediaId': media, 'trackId': track, 'start': 0})['createdId']
api.call('edit.apply', path=project,
         command={'op': 'frameClip', 'clipId': clip, 'framing': 'fill', 'at': 0})
steps['import'] = time.perf_counter() - step
print('import:', steps['import'])
step = time.perf_counter()
cut = api.call('silence.cut', path=project, clipId=clip)
steps['silenceCut'] = time.perf_counter() - step
print('silenceCut:', steps['silenceCut'], 'removed', cut['removedSeconds'], 'seconds')
step = time.perf_counter()
project_state = api.call('project.get', path=project)['project']
clips = [item for timeline in project_state['timelines'] for item in timeline['clips']
         if item.get('kind', 'video') == 'video']
assert clips, 'no video left to export'
api.call('edit.apply', path=project, command={'op': 'batch', 'commands': [
    {'op': 'updateClip', 'clipId': item['id'], 'patch': {'filters': [{'id': look, 'params': {}, 'enabled': True}]}}
    for item in clips]})
steps['colour'] = time.perf_counter() - step
print('colour:', steps['colour'])
output = str(Path(project) / 'film.mp4')
step = time.perf_counter()
job = api.call('export.run', path=project, output=output, width=1080, height=1920,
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
steps['export'] = time.perf_counter() - step
total = time.perf_counter() - start
proof = json.loads(subprocess.check_output([ffprobe, '-v', 'error', '-show_entries',
    'format=duration:stream=codec_type,codec_name,width,height', '-of', 'json', output], text=True))
assert any(s['codec_name'] == 'h264' and s.get('width') == 1080 and s.get('height') == 1920
           for s in proof['streams']), proof
assert any(s['codec_name'] == 'aac' for s in proof['streams']), proof
after = float(proof['format']['duration'])
report = {'sourceSeconds': before, 'outputSeconds': after, 'minutesIn': before/60,
          'minutesOut': after/60, 'look': look, 'silences': cut['count'],
          'silenceSecondsRemoved': cut['removedSeconds'], 'captionsEnabled': False,
          'stepSeconds': steps, 'totalSeconds': total}
for name, data in [('report.json', report), ('film-probe.json', proof)]:
    Path('out', name).write_text(json.dumps(data, indent=2), encoding='utf-8')
shutil.copyfile(output, Path('out', 'film.mp4'))
print(json.dumps(report, indent=2))
