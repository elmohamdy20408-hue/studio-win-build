#!/usr/bin/env python3
"""Cut the silence out of a ten-minute take and check the arithmetic.

The take is the same eleven seconds of real speech thirty times over, with nine
seconds of true silence after each repeat: ten minutes exactly, of which four
and a half are silence the app is supposed to find. The app measures that
silence through its own API and cuts it in one undo step; this checks the answer
from the files afterwards - how long the take was, how long the exported film
is, how much of the inserted silence went, how much of the speech survived, and
whether the exported film matches what the app said it had made.

The audio is read here as raw samples and measured window by window, so the
program's number is checked by arithmetic that shares no code with it.
"""
import json
import math
import os
import re
import socket
import struct
import subprocess
import sys
import time
from pathlib import Path

HOST = '127.0.0.1'
PORT = 7420
SETTINGS = Path(os.environ['APPDATA']) / 'app.concat.editor' / 'settings.json'
LOCATION = Path(os.environ['USERPROFILE']) / 'silence-check'
PROJECT = LOCATION / 'Silence Test'
THRESHOLD_DB = -35.0
MIN_SILENCE = 0.5
PADDING = 0.1

RATE = 16000
WINDOW_SECONDS = 0.02
SPEECH_SECONDS = 11.0
SILENCE_SECONDS = 9.0
REPEATS = 30
CYCLE = SPEECH_SECONDS + SILENCE_SECONDS


def connect():
    for _ in range(120):
        try:
            return socket.create_connection((HOST, PORT), timeout=1)
        except OSError:
            time.sleep(0.5)
    raise TimeoutError('App loopback API never listened on 7420')


class Api:
    def __init__(self):
        token = json.loads(SETTINGS.read_text(encoding='utf-8'))['server']['token']
        self.sock = connect()
        self.wire = self.sock.makefile('rwb')
        self.sock.settimeout(600)
        self.request_id = 0
        self.call('auth', token=token)

    def call(self, method, **params):
        self.request_id += 1
        self.wire.write(json.dumps({'jsonrpc': '2.0', 'id': self.request_id,
                                    'method': method, 'params': params}).encode('ascii') + b'\n')
        self.wire.flush()
        while line := self.wire.readline():
            obj = json.loads(line)
            if obj.get('id') != self.request_id:
                continue
            if 'error' in obj:
                raise RuntimeError(f"{method}: {obj['error'].get('message', 'refused')}")
            return obj['result']
        raise ConnectionError(f'App closed the connection during {method}')


def view(api):
    return api.call('project.get', path=str(PROJECT))


def clips(api):
    raw = view(api)
    project = raw.get('project') or {}
    timelines = project.get('timelines') or []
    active = project.get('activeTimelineId')
    chosen = next((t for t in timelines if t.get('id') == active), timelines[0] if timelines else {})
    return chosen.get('clips') or []


def duration_of(ffmpeg, path):
    """The container's stated duration, in seconds."""
    done = subprocess.run([ffmpeg, '-hide_banner', '-i', str(path)], capture_output=True, text=True)
    match = re.search(r'Duration:\s*(\d+):(\d+):(\d+\.\d+)', done.stderr or '')
    if not match:
        raise RuntimeError(f'no duration in {path}')
    hours, minutes, seconds = match.groups()
    return int(hours) * 3600 + int(minutes) * 60 + float(seconds)


def profile(ffmpeg, path):
    """The file's sound as one dBFS number per twenty milliseconds."""
    done = subprocess.run([ffmpeg, '-v', 'error', '-i', str(path), '-vn',
                           '-ac', '1', '-ar', str(RATE), '-f', 'f32le', '-'],
                          capture_output=True)
    if done.returncode != 0:
        raise RuntimeError(f'could not decode {path}: {done.stderr[:200]!r}')
    raw = done.stdout
    window = int(round(RATE * WINDOW_SECONDS))
    count = len(raw) // (4 * window)
    levels = []
    for index in range(count):
        chunk = raw[index * 4 * window:(index + 1) * 4 * window]
        values = struct.unpack('<%df' % window, chunk)
        power = sum(v * v for v in values) / window
        levels.append(10.0 * math.log10(power) if power > 0.0 else float('-inf'))
    return levels


def spans_from(levels):
    """The stretches this file calls silence, by the same rule the app states."""
    spans = []
    run = None
    for index, level in enumerate(levels):
        start = index * WINDOW_SECONDS
        end = start + WINDOW_SECONDS
        quiet = level < THRESHOLD_DB
        if quiet and run is None:
            run = [start, end]
        elif quiet:
            run[1] = end
        elif run is not None:
            spans.append(run)
            run = None
    if run is not None:
        spans.append(run)
    cut = []
    for start, end in spans:
        if end - start < MIN_SILENCE:
            continue
        start, end = start + PADDING, end - PADDING
        if end - start >= 0.05:
            cut.append([round(start, 3), round(end, 3)])
    return cut


def loud_seconds(levels):
    """Seconds whose twenty-millisecond window carries sound above the threshold."""
    return round(sum(1 for level in levels if level >= THRESHOLD_DB) * WINDOW_SECONDS, 3)


def inserted_blocks(seconds):
    """The nine seconds of true silence after each repeat, in the take's seconds."""
    blocks = []
    for repeat in range(REPEATS):
        start = repeat * CYCLE + SPEECH_SECONDS
        end = start + SILENCE_SECONDS
        if end <= seconds:
            blocks.append((start, end))
    return blocks


def overlap(span, block):
    start = max(span[0], block[0])
    end = min(span[1], block[1])
    return max(0.0, end - start)


def matches(app_spans, mine, tolerance=0.35):
    """How many of the app's spans an independently found span agrees with."""
    agreed = 0
    for span in app_spans:
        middle = (span['start'] + span['end']) / 2.0
        if any(other[0] - tolerance <= middle <= other[1] + tolerance for other in mine):
            agreed += 1
    return agreed


def make_project(api, clip):
    """A project with the take imported and laid at zero, and its clip id."""
    LOCATION.mkdir(parents=True, exist_ok=True)
    if PROJECT.exists():
        import shutil
        shutil.rmtree(PROJECT)
    api.call('project.create', location=str(LOCATION), name=PROJECT.name,
             video={'width': 1280, 'height': 720, 'rateNum': 30, 'rateDen': 1})
    api.call('media.import', path=str(PROJECT), file=clip)
    bin_items = (view(api).get('project') or {}).get('media') or []
    if not bin_items:
        raise RuntimeError('the take did not land in the bin')
    media = bin_items[-1]['id']
    track = api.call('edit.apply', path=str(PROJECT),
                     command={'op': 'addTrack', 'bottom': True})['createdId']
    made = api.call('edit.apply', path=str(PROJECT),
                    command={'op': 'addClip', 'mediaId': media, 'trackId': track, 'start': 0})
    # Written to disk: the window opens the folder, not this session, so a
    # project left only in memory is an empty window.
    api.call('project.save', path=str(PROJECT))
    return made['createdId']


def export(api, output):
    if os.path.isfile(output):
        os.remove(output)
    started = api.call('export.run', path=str(PROJECT), output=output,
                       crf=40, preset='ultrafast', width=480, height=270)
    job = started['job'] if isinstance(started, dict) else ''
    if not job:
        return False, 'the export did not name a job'
    deadline = time.time() + 1800
    while time.time() < deadline:
        status = api.call('export.status', job=job)
        state = (status or {}).get('state')
        if state == 'done':
            return True, ''
        if state in ('failed', 'cancelled'):
            error = (status or {}).get('error') or {}
            return False, f"{state}: {error.get('message', '')}"[:300]
        time.sleep(2)
    return False, 'the export never finished'


def main():
    if sys.argv[1] == 'enable':
        if SETTINGS.exists():
            raise RuntimeError('This fixture must run in a fresh Windows profile')
        SETTINGS.parent.mkdir(parents=True, exist_ok=True)
        import secrets
        SETTINGS.write_text(json.dumps({'server': {'enabled': True, 'listen': f'{HOST}:{PORT}',
                                                   'token': secrets.token_urlsafe(32)}}), encoding='utf-8')
        return 0

    if sys.argv[1] == 'prepare':
        # A project with the take on its timeline and nothing cut: what the
        # window is opened on when the tray's own button is what gets tested.
        clip, ffmpeg = sys.argv[2], sys.argv[3]
        api = Api()
        make_project(api, clip)
        print('prepared ' + str(PROJECT))
        return 0

    clip, ffmpeg, work = sys.argv[2], sys.argv[3], sys.argv[4]
    os.makedirs(work, exist_ok=True)
    api = Api()

    clip_id = make_project(api, clip)
    placed = clips(api)
    print(f'placed {len(placed)} clip(s); timeline says {sum(c["duration"] for c in placed):.3f} s')

    report = api.call('silence.cut', path=str(PROJECT), clipId=clip_id,
                      thresholdDb=THRESHOLD_DB, minSilence=MIN_SILENCE, padding=PADDING)
    print('silence.cut: ' + json.dumps({k: report[k] for k in
                                        ('count', 'removedSeconds', 'durationBefore', 'durationAfter')}))

    output = os.path.join(work, 'out.mp4')
    ok, why = export(api, output)
    if not ok or not os.path.isfile(output):
        raise RuntimeError(f'the export failed: {why}')

    take = duration_of(ffmpeg, clip)
    film = duration_of(ffmpeg, output)
    take_levels = profile(ffmpeg, clip)
    film_levels = profile(ffmpeg, output)
    mine = spans_from(take_levels)
    blocks = inserted_blocks(take)

    app_spans = [[span['start'], span['end']] for span in report['spans']]
    inserted_gone = round(sum(overlap(span, block) for span in app_spans for block in blocks), 3)
    inserted_total = round(sum(end - start for start, end in blocks), 3)
    speech_gone = round(sum(span[1] - span[0] for span in app_spans) - inserted_gone, 3)

    take_loud = loud_seconds(take_levels)
    film_loud = loud_seconds(film_levels)
    result = {
        'take': {'file': str(clip), 'seconds': round(take, 3), 'minutes': round(take / 60.0, 3),
                 'loud_seconds': take_loud, 'inserted_silence_seconds': inserted_total},
        'film': {'file': output, 'seconds': round(film, 3), 'minutes': round(film / 60.0, 3),
                 'loud_seconds': film_loud},
        'cut': {'count': report['count'], 'removed_seconds': report['removedSeconds'],
                'duration_before': report['durationBefore'], 'duration_after': report['durationAfter'],
                'threshold_db': report['thresholdDb'], 'min_silence': report['minSilence'],
                'padding': report['padding'],
                'inserted_silence_removed': inserted_gone,
                'speech_pauses_removed': speech_gone},
        'independent': {'spans_found': len(mine), 'spans_agreed': matches(report['spans'], mine),
                        'silence_seconds': round(sum(end - start for start, end in mine), 3)},
        'saved_seconds': round(take - film, 3),
        'saved_minutes': round((take - film) / 60.0, 3),
        'take_minutes': round(take / 60.0, 3),
        'film_minutes': round(film / 60.0, 3),
        'speech_kept_percent': round(100.0 * film_loud / take_loud, 2) if take_loud else 0.0,
        'inserted_silence_removed_percent': round(100.0 * inserted_gone / inserted_total, 2) if inserted_total else 0.0,
        'export_matches_report': abs(film - report['durationAfter']) < 0.5,
    }
    (Path(work) / 'silence-check.json').write_text(json.dumps(result, indent=2), encoding='utf-8')
    print(json.dumps({k: result[k] for k in
                      ('take_minutes', 'film_minutes', 'saved_minutes', 'speech_kept_percent',
                       'inserted_silence_removed_percent', 'export_matches_report')}, indent=1))
    return 0


if __name__ == '__main__':
    sys.exit(main())
