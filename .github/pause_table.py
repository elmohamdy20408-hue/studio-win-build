"""Where the silence cut starts working, at exact pause lengths.

The last measurement used a gate that quantises to frame boundaries, so its
"half-second" pauses were really 0.4907 and 0.512. This one builds the sound
sample by sample with aevalsrc, so a four-tenths pause is four tenths, and
runs the app's own cut over each length twice: once at the default minimum,
once with the minimum lowered, without changing any default anywhere.
"""
import json
import subprocess
import sys
from pathlib import Path

from pipeline_run import Api, seconds

installed = sys.argv[1]
ffmpeg = str(Path(installed) / 'ffmpeg.exe')
ffprobe = str(Path(installed) / 'ffprobe.exe')
work = Path(sys.argv[2])
work.mkdir(parents=True, exist_ok=True)
out = Path('out')
out.mkdir(exist_ok=True)

PAUSES = [0.3, 0.4, 0.5, 0.6, 0.8, 1.0]
TONE = 3.0
PERIODS = 10
PADDING = 0.1

api = Api()
api.sock.settimeout(3600)
rows = []

for pause in PAUSES:
    period = TONE + pause
    total = round(period * PERIODS, 3)
    clip = work / f'pauses-{str(pause).replace(".", "_")}.mp4'
    # A tone that stops exactly at the end of each period: aevalsrc is
    # evaluated per sample, so the pause is the length it is asked for.
    source = (f"aevalsrc='0.5*sin(2*PI*320*t)*lt(mod(t,{period}),{TONE})'"
              f":s=48000:d={total}")
    build = subprocess.run(
        [ffmpeg, '-v', 'error', '-y', '-f', 'lavfi',
         '-i', f'testsrc2=size=640x360:rate=30:duration={total}',
         '-f', 'lavfi', '-i', source, '-ac', '1',
         '-c:v', 'libopenh264', '-b:v', '1M', '-c:a', 'aac', '-b:a', '96k', str(clip)],
        capture_output=True, text=True)
    if build.returncode != 0:
        raise RuntimeError(f'could not build the {pause} take: {build.stderr[:300]}')

    # What is really in the sound, by ffmpeg's own detector.
    heard = subprocess.run(
        [ffmpeg, '-hide_banner', '-i', str(clip),
         '-af', 'silencedetect=noise=-35dB:d=0.1', '-f', 'null', 'NUL'],
        capture_output=True, text=True)
    starts = [line for line in heard.stderr.splitlines() if 'silence_start' in line]
    durations = [float(line.split('silence_duration:')[1].split()[0])
                 for line in heard.stderr.splitlines() if 'silence_duration:' in line]

    row = {'pause': pause, 'periods': PERIODS, 'source_seconds': total,
           'ffmpeg_pauses': len(starts),
           'ffmpeg_pause_seconds': sorted({round(d, 3) for d in durations})}
    for label, minimum in (('default', None), ('min_0.3', 0.3)):
        location = work / f'project-{pause}-{label}'
        if location.exists():
            import shutil
            shutil.rmtree(location)
        location.mkdir(parents=True, exist_ok=True)
        project = location / 'Pause Test'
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
        params = {'path': str(project), 'clipId': piece}
        if minimum is not None:
            params['minSilence'] = minimum
        cut = api.call('silence.cut', **params)
        row[label] = {'found': cut['count'],
                      'removed': round(cut['removedSeconds'], 3),
                      'after': round(cut['durationAfter'], 3)}
    # What the default should remove, if every pause of that length counts:
    # the pause less the air kept on each side, per period.
    qualifying = PERIODS if pause >= 0.5 else 0
    row['expected_at_default'] = {
        'found': qualifying,
        'removed': round(qualifying * max(0.0, pause - 2 * PADDING), 3)}
    row['expected_at_min_0.3'] = {
        'found': PERIODS,
        'removed': round(PERIODS * max(0.0, pause - 2 * PADDING), 3)}
    rows.append(row)
    print(json.dumps(row))
    (out / 'pause-table.json').write_text(json.dumps(rows, indent=2), encoding='utf-8')

print('done: ' + str(len(rows)) + ' takes')
