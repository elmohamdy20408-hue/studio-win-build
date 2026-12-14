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

The app is already running with its Automation server on when this starts; the
project is made through that server, so the window on screen is never the one
being edited.
"""
import json
import os
import re
import shutil
import socket
import subprocess
import sys
import tempfile
import time
import zipfile
from pathlib import Path

HOST = '127.0.0.1'
PORT = 7420
SETTINGS = Path(os.environ['APPDATA']) / 'app.concat.editor' / 'settings.json'
LOCATION = Path(os.environ['USERPROFILE']) / 'audio-check'
PROJECT = LOCATION / 'Audio Test'
AUDIBLE_DB = 0.5
REPO = Path(__file__).resolve().parents[1]


def seed_packages(config, source):
    """Copy every package folder in `source` into the app's effects folder.

    The build ships some audio packages inside the program and the rest in
    the drop beside the harness; the app only lists what is in its folder, so
    a measurement that skipped this would quietly leave them out.
    """
    target = os.path.join(config, 'effects')
    os.makedirs(target, exist_ok=True)
    seeded = []
    staging = None
    if source and os.path.isfile(source) and zipfile.is_zipfile(source):
        staging = tempfile.mkdtemp(prefix='packages-')
        with zipfile.ZipFile(source) as archive:
            archive.extractall(staging)
        source = staging
    if source and os.path.isdir(source):
        for root, dirs, files in os.walk(source):
            if 'effect.toml' in files or 'preset.toml' in files:
                name = os.path.basename(root)
                destination = os.path.join(target, name)
                if os.path.isdir(destination):
                    shutil.rmtree(destination)
                shutil.copytree(root, destination)
                seeded.append(name)
                dirs[:] = []
    if staging:
        shutil.rmtree(staging, ignore_errors=True)
    print(f'seeded {len(seeded)} package folders into {target}')
    return sorted(set(seeded))


def expected_audio(root):
    """Every audio package id the source tree carries."""
    ids = set()
    for dirpath, _dirs, files in os.walk(root):
        if 'effect.toml' not in files:
            continue
        text = Path(dirpath, 'effect.toml').read_text(encoding='utf-8', errors='replace')
        kind = re.search(r'^kind\s*=\s*"([^"]+)"', text, re.M)
        pid = re.search(r'^id\s*=\s*"([^"]+)"', text, re.M)
        if kind and pid and kind.group(1) == 'audio':
            ids.add(pid.group(1))
    return ids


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
        self.sock.settimeout(180)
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
        # astats is what prints "RMS level dB" and "Peak level dB"; a chain
        # without it reports nothing, which is how the first run came back
        # with four nulls and still called itself a measurement.
        filters = f'{chain},astats' if chain else 'astats'
        args = [ffmpeg, '-v', 'info', '-y', '-i', wav, '-af', filters, '-f', 'null', '-']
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


def main():
    if sys.argv[1] == 'enable':
        if SETTINGS.exists():
            raise RuntimeError('This fixture must run in a fresh Windows profile')
        SETTINGS.parent.mkdir(parents=True, exist_ok=True)
        import secrets
        SETTINGS.write_text(json.dumps({'server': {'enabled': True, 'listen': f'{HOST}:{PORT}',
                                                   'token': secrets.token_urlsafe(32)}}), encoding='utf-8')
        if len(sys.argv) > 2 and sys.argv[2]:
            seed_packages(str(SETTINGS.parent), sys.argv[2])
        return 0

    clip, ffmpeg, work = sys.argv[2], sys.argv[3], sys.argv[4]
    os.makedirs(work, exist_ok=True)
    api = Api()

    LOCATION.mkdir(parents=True, exist_ok=True)
    if PROJECT.exists():
        shutil.rmtree(PROJECT)
    api.call('project.create', location=str(LOCATION), name=PROJECT.name,
             video={'width': 640, 'height': 360, 'rateNum': 30, 'rateDen': 1})
    api.call('media.import', path=str(PROJECT), file=clip)
    bin_items = (view(api).get('project') or {}).get('media') or []
    if not bin_items:
        raise RuntimeError('the clip did not land in the bin')
    media = bin_items[-1]['id']
    track = api.call('edit.apply', path=str(PROJECT),
                     command={'op': 'addTrack', 'bottom': True})['createdId']
    api.call('edit.apply', path=str(PROJECT),
             command={'op': 'addClip', 'mediaId': media, 'trackId': track, 'start': 0})
    made = clips(api)
    if not made:
        raise RuntimeError('the clip did not land on the timeline')
    span = max(float(c.get('duration', 3.0)) for c in made)
    print(f'seeded {PROJECT} with a clip of {span}s')

    listed = api.call('catalogue.list', kind='audio')
    packages = [p for p in (listed or []) if isinstance(p, dict) and p.get('id')]
    expected = expected_audio(REPO)
    print(f'{len(packages)} audio packages listed, {len(expected)} in the source tree')
    if not packages:
        raise RuntimeError('the catalogue listed no audio package')

    reference, why = profile(ffmpeg, clip, work, 'source')
    if reference is None:
        raise RuntimeError(f'the clip has no sound to measure: {why}')
    print('reference ' + json.dumps(reference))

    records = []
    listed_ids = {p['id'] for p in packages}
    for pid in sorted(expected - listed_ids):
        records.append({'id': pid, 'name': '', 'applied': False, 'exported': False,
                        'verdict': 'failed', 'reason': 'the app did not list it',
                        'profile': None, 'delta': None})
        print(f"  fail {pid} the app did not list it")
    for index, package in enumerate(packages):
        pid = package['id']
        record = {'id': pid, 'name': package.get('name', ''), 'applied': False,
                  'exported': False, 'verdict': 'failed', 'reason': '',
                  'profile': None, 'delta': None}
        layer = ''
        try:
            made_layer = api.call('edit.apply', path=str(PROJECT),
                                  command={'op': 'addLayerClip', 'start': 0.0, 'duration': span,
                                           'effectId': pid, 'name': pid, 'sound': True})
            layer = (made_layer or {}).get('createdId') or ''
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

        if os.path.isfile(video):
            os.remove(video)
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
              'listed': len(listed_ids), 'expected_in_source': len(expected),
              'missing_from_catalogue': sorted(expected - listed_ids),
              'packages': records}
    (Path(work) / 'audio-check.json').write_text(json.dumps(report, indent=2), encoding='utf-8')
    print(f'AUDIO {passed}/{len(records)} moved the sound by {AUDIBLE_DB} dB or more')
    return 0


if __name__ == '__main__':
    sys.exit(main())
