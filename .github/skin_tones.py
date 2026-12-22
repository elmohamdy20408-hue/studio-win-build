"""What the colour step does to skin, on a clip that is not reframed.

The gulf clip is 802x720; this project is made at 802x720 too, so every pixel
of the source sits at the same coordinate in the film and a face can be
compared with itself. One classic skin locus, measured on the source frame
and on the graded frame at the same instant: how many pixels are in it, what
their average Cr and Cb are, and how many of the source's skin pixels left
the locus after the grade.
"""
import json
import subprocess
import sys
import time
from pathlib import Path

from pipeline_run import Api

installed = sys.argv[1]
source_file = sys.argv[2]
work = Path(sys.argv[3])
work.mkdir(parents=True, exist_ok=True)
out = Path('out')
out.mkdir(exist_ok=True)

ffmpeg = str(Path(installed) / 'ffmpeg.exe')
ffprobe = str(Path(installed) / 'ffprobe.exe')
WIDTH, HEIGHT = 802, 720


def frame_rgb(path, at):
    done = subprocess.run(
        [ffmpeg, '-v', 'error', '-ss', str(at), '-i', path, '-frames:v', '1',
         '-vf', f'scale={WIDTH}:{HEIGHT}', '-f', 'rawvideo', '-pix_fmt', 'rgb24', '-'],
        capture_output=True)
    if done.returncode != 0 or len(done.stdout) < WIDTH * HEIGHT * 3:
        raise RuntimeError(f'could not read a frame at {at}: {done.stderr[:200]}')
    return done.stdout[:WIDTH * HEIGHT * 3]


def skin_stats(raw):
    """The skin locus, and the mean Cr and Cb of the pixels inside it."""
    inside = 0
    sum_cr = sum_cb = sum_y = 0.0
    mask = bytearray(WIDTH * HEIGHT)
    for i in range(0, len(raw), 3):
        r, g, b = raw[i], raw[i + 1], raw[i + 2]
        y = 0.299 * r + 0.587 * g + 0.114 * b
        cb = 128 - 0.168736 * r - 0.331264 * g + 0.5 * b
        cr = 128 + 0.5 * r - 0.418688 * g - 0.081312 * b
        if 133 <= cr <= 173 and 77 <= cb <= 127 and 40 <= y <= 250:
            inside += 1
            mask[i // 3] = 1
            sum_cr += cr
            sum_cb += cb
            sum_y += y
    total = WIDTH * HEIGHT
    return {
        'skin_pixels': inside,
        'share': round(inside / total, 4),
        'mean_cr': round(sum_cr / inside, 2) if inside else None,
        'mean_cb': round(sum_cb / inside, 2) if inside else None,
        'mean_y': round(sum_y / inside, 2) if inside else None,
    }, mask


def after_of(before_mask, raw):
    """The source's skin pixels, measured again in the graded frame."""
    inside = 0
    sum_cr = sum_cb = 0.0
    for i in range(0, len(raw), 3):
        if not before_mask[i // 3]:
            continue
        r, g, b = raw[i], raw[i + 1], raw[i + 2]
        cb = 128 - 0.168736 * r - 0.331264 * g + 0.5 * b
        cr = 128 + 0.5 * r - 0.418688 * g - 0.081312 * b
        sum_cr += cr
        sum_cb += cb
        if 133 <= cr <= 173 and 77 <= cb <= 127:
            inside += 1
    count = sum(before_mask)
    return {
        'same_pixels': count,
        'still_in_locus': inside,
        'left_locus': count - inside,
        'mean_cr': round(sum_cr / count, 2) if count else None,
        'mean_cb': round(sum_cb / count, 2) if count else None,
    }


api = Api()
api.sock.settimeout(3600)
location = work / 'project'
location.mkdir(parents=True, exist_ok=True)
project = location / 'Skin'
api.call('project.create', location=str(location), name=project.name,
         video={'width': WIDTH, 'height': HEIGHT, 'rateNum': 30, 'rateDen': 1})
api.call('media.import', path=str(project), file=source_file)
view = api.call('project.get', path=str(project))
media = (view.get('project') or {}).get('media') or []
track = api.call('edit.apply', path=str(project),
                 command={'op': 'addTrack', 'bottom': True})['createdId']
piece = api.call('edit.apply', path=str(project),
                 command={'op': 'addClip', 'mediaId': media[-1]['id'],
                          'trackId': track, 'start': 0})['createdId']
api.call('edit.apply', path=str(project),
         command={'op': 'updateClip', 'clipId': piece,
                  'patch': {'filters': [{'id': 'concat.teal-orange', 'params': {},
                                         'enabled': True}]}})

film = str(work / 'skin-out.mp4')
started = api.call('export.run', path=str(project), output=film,
                   crf=18, preset='veryfast', width=WIDTH, height=HEIGHT)
job = started['job'] if isinstance(started, dict) else ''
deadline = time.time() + 3600
while time.time() < deadline:
    status = api.call('export.status', job=job)
    if (status or {}).get('state') == 'done':
        break
    if (status or {}).get('state') in ('failed', 'cancelled'):
        raise RuntimeError('the export failed')
    time.sleep(2)
else:
    raise RuntimeError('the export never finished')

duration = float(subprocess.check_output(
    [ffprobe, '-v', 'error', '-show_entries', 'format=duration',
     '-of', 'default=nw=1:nk=1', film], text=True).strip())

samples = {}
for at in (4.0, 9.0, 14.0, 19.0):
    if at >= duration - 0.5:
        continue
    before_raw = frame_rgb(source_file, at)
    after_raw = frame_rgb(film, at)
    before, mask = skin_stats(before_raw)
    after, _ = skin_stats(after_raw)
    samples[str(at)] = {
        'source': before,
        'film': after,
        'source_skin_after_grade': after_of(mask, after_raw),
    }

result = {'source': source_file, 'width': WIDTH, 'height': HEIGHT,
          'film_seconds': round(duration, 3), 'look': 'concat.teal-orange',
          'locus': {'cr': [133, 173], 'cb': [77, 127]}, 'samples': samples}
(out / 'skin.json').write_text(json.dumps(result, indent=2), encoding='utf-8')
print(json.dumps(result, indent=2))
