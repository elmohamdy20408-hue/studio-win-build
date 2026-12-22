"""What the cut leaves behind: the air either side of each pause, measured.

The rule is that a tenth of a second is kept on each side of every cut, so a
0.6 s pause should come out as a 0.2 s gap. This builds that take, runs the
cut and an export, then asks ffmpeg's own detector what is actually left in
the exported sound: how many gaps, how long each one, and whether the film is
the length the arithmetic says.
"""
import json
import subprocess
import sys
from pathlib import Path

from pipeline_run import Api

installed = sys.argv[1]
work = Path(sys.argv[2])
work.mkdir(parents=True, exist_ok=True)
out = Path('out')
out.mkdir(exist_ok=True)

PAUSE = 0.6
TONE = 3.0
PERIODS = 10
PADDING = 0.1
period = TONE + PAUSE
total = round(period * PERIODS, 3)

ffmpeg = str(Path(installed) / 'ffmpeg.exe')
ffprobe = str(Path(installed) / 'ffprobe.exe')

clip = work / 'kept-air.mp4'
source = (f"aevalsrc='0.5*sin(2*PI*320*t)*lt(mod(t,{period}),{TONE})'"
          f":s=48000:d={total}")
build = subprocess.run(
    [ffmpeg, '-v', 'error', '-y', '-f', 'lavfi',
     '-i', f'testsrc2=size=640x360:rate=30:duration={total}',
     '-f', 'lavfi', '-i', source, '-ac', '1',
     '-c:v', 'libopenh264', '-b:v', '1M', '-c:a', 'aac', '-b:a', '96k', str(clip)],
    capture_output=True, text=True)
if build.returncode != 0:
    raise RuntimeError(f'could not build the take: {build.stderr[:300]}')

api = Api()
api.sock.settimeout(3600)
location = work / 'project'
location.mkdir(parents=True, exist_ok=True)
project = location / 'Kept Air'
api.call('project.create', location=str(location), name=project.name,
         video={'width': 640, 'height': 360, 'rateNum': 30, 'rateDen': 1})
api.call('media.import', path=str(project), file=str(clip))
view = api.call('project.get', path=str(project))
media = (view.get('project') or {}).get('media') or []
track = api.call('edit.apply', path=str(project),
                 command={'op': 'addTrack', 'bottom': True})['createdId']
piece = api.call('edit.apply', path=str(project),
                 command={'op': 'addClip', 'mediaId': media[-1]['id'],
                          'trackId': track, 'start': 0})['createdId']
cut = api.call('silence.cut', path=str(project), clipId=piece)

film = str(work / 'kept-air-out.mp4')
started = api.call('export.run', path=str(project), output=film,
                   crf=23, preset='veryfast', width=640, height=360)
job = started['job'] if isinstance(started, dict) else ''
import time
deadline = time.time() + 3600
while time.time() < deadline:
    status = api.call('export.status', job=job)
    if (status or {}).get('state') == 'done':
        break
    if (status or {}).get('state') in ('failed', 'cancelled'):
        raise RuntimeError(f"export {(status or {}).get('state')}")
    time.sleep(2)
else:
    raise RuntimeError('the export never finished')

duration = float(subprocess.check_output(
    [ffprobe, '-v', 'error', '-show_entries', 'format=duration',
     '-of', 'default=nw=1:nk=1', film], text=True).strip())

heard = subprocess.run(
    [ffmpeg, '-hide_banner', '-i', film,
     '-af', 'silencedetect=noise=-35dB:d=0.05', '-f', 'null', 'NUL'],
    capture_output=True, text=True)
gaps = [float(line.split('silence_duration:')[1].split()[0])
        for line in heard.stderr.splitlines() if 'silence_duration:' in line]

expected_gap = round(PAUSE - 2 * PADDING, 3)
expected_length = round(total - cut['removedSeconds'], 3)
result = {
    'pause': PAUSE,
    'periods': PERIODS,
    'source_seconds': total,
    'cut_found': cut['count'],
    'cut_removed': round(cut['removedSeconds'], 3),
    'output_seconds': round(duration, 3),
    'expected_output_seconds': expected_length,
    'gaps_in_output': len(gaps),
    'gap_seconds': sorted(round(g, 3) for g in gaps),
    'expected_gap_seconds': expected_gap,
    'gaps_shorter_than_expected': sum(1 for g in gaps if g < expected_gap - 0.03),
    'gaps_longer_than_expected': sum(1 for g in gaps if g > expected_gap + 0.03),
    'film_bytes': Path(film).stat().st_size,
}
(out / 'kept-air.json').write_text(json.dumps(result, indent=2), encoding='utf-8')
print(json.dumps(result, indent=2))
