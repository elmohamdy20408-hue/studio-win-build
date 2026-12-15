"""Exercise the installed program with exactly one editing request."""
import json
from pathlib import Path
import shutil
import subprocess
import sys
from pipeline_run import Api, seconds

source, workspace, installed, requested = sys.argv[1:]
work = Path(workspace)
work.mkdir(parents=True, exist_ok=True)
ffprobe = Path(installed) / 'ffprobe.exe'
measured = seconds(str(ffprobe), source)
assert abs(measured - int(requested)) <= 0.15, (measured, requested)
api = Api()
api.sock.settimeout(21_000)
reply = api.call('pipeline.run', source=source, location=str(work), width=1080,
                 height=1920, look='concat.teal-orange', language='en')
result = Path(reply['output'])
on_disk = json.loads(Path(reply['report']).read_text(encoding='utf-8'))
assert on_disk == reply, 'response and JSON report differ'
proof = json.loads(subprocess.check_output([str(ffprobe), '-v', 'error',
    '-show_entries', 'format=duration:stream=codec_type,codec_name,width,height',
    '-of', 'json', str(result)], text=True))
assert any(s['codec_name'] == 'h264' and s.get('width') == 1080 and s.get('height') == 1920
           for s in proof['streams']), proof
assert any(s['codec_name'] == 'aac' for s in proof['streams']), proof
assert abs(float(proof['format']['duration']) - 60 * reply['minutesOut']) < 0.2, proof
assert abs(measured - 60 * reply['minutesIn']) < 0.2, reply['minutesIn']
assert set(reply['stepSeconds']) == {'import', 'silenceCut', 'colour', 'captions', 'export'}
assert all(value > 0 for value in reply['stepSeconds'].values()), reply['stepSeconds']
assert sum(reply['stepSeconds'].values()) <= reply['totalSeconds'] + 0.01
assert reply['captions'] == len(reply['captionLines']) and reply['captions'] > 0
assert reply['look'] == 'concat.teal-orange'
if 'sentences' in reply:
    assert 0 < reply['sentences'] <= reply['captions']
    for cue in reply['captionLines']:
        rows = cue.splitlines()
        assert 1 <= len(rows) <= 2 and all(1 <= len(row.split()) <= 7 for row in rows), cue

for filename, data in [('report.json', reply), ('film-probe.json', proof)]:
    Path('out', filename).write_text(json.dumps(data, indent=2), encoding='utf-8')
shutil.copyfile(result, Path('out', 'film.mp4'))
print(json.dumps({k: v for k, v in reply.items() if k != 'captionLines'}, indent=2))
