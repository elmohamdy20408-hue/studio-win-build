#!/usr/bin/env python3
"""Cut the silence out of a ten-minute take and check the arithmetic.

The app measures the silence and cuts it in one undo step; this asks it to do
that through its own API and then checks the answer from the files: how long
the take was, how long the exported film is, and how much of the difference
was silence rather than speech. The silence in both files is measured here
with ffmpeg's own detector, so the program's number is checked by something
that shares no code with it.
"""
import json
import os
import re
import socket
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


def silence_seconds(ffmpeg, path):
    """How many seconds of the file's sound stay under the threshold."""
    done = subprocess.run(
        [ffmpeg, '-hide_banner', '-nostats', '-i', str(path), '-vn',
         '-af', f'silencedetect=noise={THRESHOLD_DB}dB:d={MIN_SILENCE}', '-f', 'null', '-'],
        capture_output=True, text=True)
    total = 0.0
    for match in re.finditer(r'silence_duration:\s*([0-9.]+)', done.stderr or ''):
        total += float(match.group(1))
    return round(total, 3)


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

    clip, ffmpeg, work = sys.argv[2], sys.argv[3], sys.argv[4]
    os.makedirs(work, exist_ok=True)
    api = Api()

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
    clip_id = made['createdId']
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
    take_silence = silence_seconds(ffmpeg, clip)
    film_silence = silence_seconds(ffmpeg, output)
    take_speech = round(take - take_silence, 3)
    film_speech = round(film - film_silence, 3)
    speech_kept = round(100.0 * film_speech / take_speech, 2) if take_speech else 0.0
    result = {
        'take': {'file': str(clip), 'seconds': round(take, 3),
                 'silence_seconds': take_silence, 'speech_seconds': take_speech},
        'film': {'file': output, 'seconds': round(film, 3),
                 'silence_seconds': film_silence, 'speech_seconds': film_speech},
        'cut': {'count': report['count'], 'removed_seconds': report['removedSeconds'],
                'duration_before': report['durationBefore'],
                'duration_after': report['durationAfter'],
                'threshold_db': report['thresholdDb'], 'min_silence': report['minSilence'],
                'padding': report['padding'], 'spans': report['spans']},
        'saved_seconds': round(take - film, 3),
        'saved_minutes': round((take - film) / 60.0, 3),
        'take_minutes': round(take / 60.0, 3),
        'film_minutes': round(film / 60.0, 3),
        'speech_kept_percent': speech_kept,
        'export_matches_report': abs(film - report['durationAfter']) < 0.5,
    }
    (Path(work) / 'silence-check.json').write_text(json.dumps(result, indent=2), encoding='utf-8')
    print(json.dumps({k: result[k] for k in
                      ('take_minutes', 'film_minutes', 'saved_minutes',
                       'speech_kept_percent', 'export_matches_report')}, indent=1))
    return 0


if __name__ == '__main__':
    sys.exit(main())
