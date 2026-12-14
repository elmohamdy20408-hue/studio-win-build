#!/usr/bin/env python3
"""Measure what each audio package does to the sound.

The picture has a parity harness because the card and the CPU can disagree.
Sound has no such split - every audio package is an FFmpeg filter chain, run
by the same libavfilter on every machine - so the honest measurement is the
one this makes: export the clip through the app with the package applied, read
the sound back, and compare it with the sound that went in. RMS, peak and the
low and high band levels, in dBFS, with the change each package made.

A package that moves any of those by half a decibel or more did something; one
that moves nothing is counted as no change, whatever the layer said.
"""
import json
import os
import socket
import subprocess
import sys
import time
from pathlib import Path

HOST = '127.0.0.1'
PORT = 7420
SETTINGS = Path(os.environ['APPDATA']) / 'app.concat.editor' / 'settings.json'
LOCATION = Path(os.environ['USERPROFILE']) / 'audio-check'
PROJECT = LOCATION / 'Audio Test'
AUDIBLE_DB = 0.5


def connect():
    for _ in range(80):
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
        self.sock.settimeout(120)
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


def level(text, label):
    for line in text.splitlines():
        if label in line:
            try:
                return round(float(line.split(':', 1)[1].strip()), 3)
            except (IndexError, ValueError):
                continue
    return None


def profile(ffmpeg, media, work, tag):
    """RMS, peak and the band levels of a file's sound, in dBFS."""
    wav = os.path.join(work, f'audio-{tag}.wav')
    if os.path.isfile(wav):
        os.remove(wav)
    done = subprocess.run([ffmpeg, '-v', 'error', '-y', '-i', media, '-vn',
                           '-ac', '1', '-ar', '48000', wav],
                          capture_output=True, text=True, timeout=300)
    if done.returncode != 0 or not os.path.isfile(wav):
        return None, (done.stderr or '').strip()[:200] or 'no sound in the file'

    def stats(chain):
        args = [ffmpeg, '-v', 'info', '-y', '-i', wav]
        if chain:
            args += ['-af', chain]
        args += ['-f', 'null', '-']
        run = subprocess.run(args, capture_output=True, text=True, timeout=300)
        return level(run.stderr, 'RMS level dB'), level(run.stderr, 'Peak level dB')

    rms, peak = stats('')
    low, _ = stats('lowpass=f=200')
    high, _ = stats('highpass=f=2000')
    return {'rms_db': rms, 'peak_db': peak, 'low_db': low, 'high_db': high}, ''


def export(api, output):
    """Render the project and wait for the job to end; returns (ok, why)."""
    if os.path.isfile(output):
        os.remove(output)
    started = api.call('export.run', path=str(PROJECT), output=output,
                       crf=40, preset='ultrafast', width=320, height=180)
    job = started['job'] if isinstance(started, dict) else ''
    if not job:
        return False, 'the export did not name a job'
    deadline = time.time() + 300
    while time.time() < deadline:
        status = api.call('export.status', job=job)
        state = (status or {}).get('state')
        if state == 'done':
            return True, ''
        if state in ('failed', 'cancelled'):
            error = (status or {}).get('error') or {}
            return False, f"{state}: {error.get('message', '')}"[:300]
        time.sleep(0.5)
    return False, 'the export never finished'


def seed(clip):
    api = Api()
    LOCATION.mkdir(parents=True, exist_ok=True)
    import shutil
    if PROJECT.exists():
        shutil.rmtree(PROJECT)
    api.call('project.create', location=str(LOCATION), name=PROJECT.name)
    api.call('media.import', path=str(PROJECT), file=clip)
    bin_items = (view(api).get('project') or {}).get('media') or []
    if not bin_items:
        raise RuntimeError('the clip did not land in the bin')
    media = bin_items[-1]['id']
    track = api.call('edit.apply', path=str(PROJECT),
                     command={'op': 'addTrack', 'bottom': True})['createdId']
    api.call('edit.apply', path=str(PROJECT),
             command={'op': 'addClip', 'mediaId': media, 'trackId': track, 'start': 0})
    api.call('project.setVideo', path=str(PROJECT),
             video={'width': 640, 'height': 360, 'rateNum': 30, 'rateDen': 1})
    made = clips(api)
    if not made:
        raise RuntimeError('the clip did not land on the timeline')
    api.call('project.close', path=str(PROJECT), save=True)
    print(f'seeded {PROJECT} with a clip of {made[0].get("duration")}s')
    return 0


def main():
    if sys.argv[1] == 'enable':
        if SETTINGS.exists():
            raise RuntimeError('This fixture must run in a fresh Windows profile')
        SETTINGS.parent.mkdir(parents=True, exist_ok=True)
        import secrets
        SETTINGS.write_text(json.dumps({'server': {'enabled': True, 'listen': f'{HOST}:{PORT}',
                                                   'token': secrets.token_urlsafe(32)}}), encoding='utf-8')
        return 0
    if sys.argv[1] == 'seed':
        return seed(sys.argv[2])

    clip, ffmpeg, work = sys.argv[2], sys.argv[3], sys.argv[4]
    os.makedirs(work, exist_ok=True)
    api = Api()

    listed = api.call('catalogue.list', kind='audio')
    packages = [p for p in (listed or []) if isinstance(p, dict) and p.get('id')]
    print(f'{len(packages)} audio packages listed')
    if not packages:
        raise RuntimeError('the catalogue listed no audio package')

    span = max((float(c.get('duration', 3.0)) for c in clips(api)), default=3.0)

    reference, why = profile(ffmpeg, clip, work, 'source')
    if reference is None:
        raise RuntimeError(f'the clip has no sound to measure: {why}')
    print('reference ' + json.dumps(reference))

    records = []
    for index, package in enumerate(packages):
        pid = package['id']
        record = {'id': pid, 'name': package.get('name', ''), 'applied': False,
                  'exported': False, 'verdict': 'failed', 'reason': '',
                  'profile': None, 'delta': None}
        layer = ''
        try:
            made = api.call('edit.apply', path=str(PROJECT),
                            command={'op': 'addLayerClip', 'start': 0.0, 'duration': span,
                                     'effectId': pid, 'name': pid, 'sound': True})
            layer = (made or {}).get('createdId') or ''
        except RuntimeError as refusal:
            record['reason'] = f'the app refused it: {refusal}'[:300]
            records.append(record)
            print(f"{record['verdict']:>6} {pid} refused: {record['reason'][:120]}")
            continue
        record['applied'] = bool(layer)
        if not layer:
            record['reason'] = 'the layer was not minted'
            records.append(record)
            print(f"{record['verdict']:>6} {pid} no layer")
            continue

        video = os.path.join(work, f'audio-export-{index:03d}.mp4')
        ok, why_export = export(api, video)
        if ok and os.path.isfile(video) and os.path.getsize(video):
            got, why = profile(ffmpeg, video, work, f'{index:03d}')
            record['exported'] = got is not None
            if got is None:
                record['reason'] = why
            else:
                record['profile'] = got
                delta = {}
                for key in ('rms_db', 'peak_db', 'low_db', 'high_db'):
                    if got.get(key) is not None and reference.get(key) is not None:
                        delta[key] = round(got[key] - reference[key], 3)
                record['delta'] = delta
                moved = max((abs(v) for v in delta.values()), default=0.0)
                record['moved_db'] = round(moved, 3)
                if moved >= AUDIBLE_DB:
                    record['verdict'] = 'passed'
                else:
                    record['reason'] = (f'the sound came back within {moved:.2f} dB '
                                        f'of the one it was given')
        else:
            record['reason'] = why_export or 'the export wrote no file'

        try:
            api.call('edit.apply', path=str(PROJECT),
                     command={'op': 'removeClips', 'clipIds': [layer]})
        except RuntimeError as trouble:
            record['reason'] = (record['reason'] + f' (and the layer stayed: {trouble})')[:300]
        records.append(record)
        print(f"{record['verdict']:>6} {pid} {json.dumps(record['delta'])} {record['reason'][:90]}")

    passed = sum(1 for r in records if r['verdict'] == 'passed')
    report = {'reference': reference, 'audible_db': AUDIBLE_DB,
              'counts': {'passed': passed, 'failed': len(records) - passed},
              'packages': records}
    (Path(work) / 'audio-check.json').write_text(json.dumps(report, indent=2), encoding='utf-8')
    print(f'AUDIO {passed}/{len(records)} moved the sound by {AUDIBLE_DB} dB or more')
    return 0


if __name__ == '__main__':
    sys.exit(main())
