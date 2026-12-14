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


def dig_id(structured, text):
    if isinstance(structured, dict):
        for key in ('createdId', 'id', 'clipId'):
            if isinstance(structured.get(key), str):
                return structured[key]
    return ''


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
        clip = sys.argv[2]
        api = Api()
        LOCATION.mkdir(parents=True, exist_ok=True)
        import shutil
        if PROJECT.exists():
            shutil.rmtree(PROJECT)
        api.call('project.create', location=str(LOCATION), name=PROJECT.name)
        media = api.call('media.import', path=str(PROJECT), file=clip)['createdId']
        track = api.call('edit.apply', path=str(PROJECT),
                         command={'op': 'addTrack', 'bottom': True})['createdId']
        api.call('edit.apply', path=str(PROJECT),
                 command={'op': 'addClip', 'mediaId': media, 'trackId': track, 'start': 0})
        api.call('project.setVideo', path=str(PROJECT),
                 video={'width': 640, 'height': 360, 'rateNum': 30, 'rateDen': 1})
        api.call('project.close', path=str(PROJECT), save=True)
        print(f'seeded {PROJECT}')
        return 0

    clip, ffmpeg, work = sys.argv[2], sys.argv[3], sys.argv[4]
    os.makedirs(work, exist_ok=True)
    api = Api()
    listed = api.call('effects_list', kind='audio')
    packages = listed.get('effects') if isinstance(listed, dict) else listed
    packages = [p for p in packages or [] if isinstance(p, dict) and p.get('id')]
    print(f'{len(packages)} audio packages listed')

    reference, why = profile(ffmpeg, clip, work, 'source')
    if reference is None:
        raise RuntimeError(f'the clip has no sound to measure: {why}')
    print('reference ' + json.dumps(reference))

    records = []
    for index, package in enumerate(packages):
        pid = package['id']
        record = {'id': pid, 'applied': False, 'exported': False, 'verdict': 'failed',
                  'reason': '', 'profile': None, 'delta': None}
        ok, text, _, structured = api.call('effect_layer_add', {
            'path': str(PROJECT), 'start': 0.0, 'duration': 3.0,
            'effectId': pid, 'name': pid, 'sound': True})
        layer = dig_id(structured, text) if ok else ''
        record['applied'] = bool(layer)
        if not layer:
            record['reason'] = f'the app refused it: {str(text)[:300]}'
            records.append(record)
            continue
        video = os.path.join(work, f'audio-export-{index:03d}.mp4')
        if os.path.isfile(video):
            os.remove(video)
        ok, text, _, _ = api.call('export_start', {
            'path': str(PROJECT), 'output': video, 'crf': 40, 'preset': 'ultrafast',
            'width': 320, 'height': 180})
        if ok:
            job = ''
            try:
                answer = json.loads(text)
                if isinstance(answer, dict) and isinstance(answer.get('job'), str):
                    job = answer['job']
            except (TypeError, ValueError):
                pass
            if job:
                api.call('export_wait', {'path': str(PROJECT), 'job': job, 'timeoutSeconds': 240})
        if os.path.isfile(video) and os.path.getsize(video):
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
                if moved >= AUDIBLE_DB:
                    record['verdict'] = 'passed'
                else:
                    record['reason'] = f'the sound came back within {moved:.2f} dB of the one it was given'
        else:
            record['reason'] = 'the export wrote no file'
        api.call('clips_remove', {'path': str(PROJECT), 'clipIds': [layer]})
        records.append(record)
        print(f"{record['verdict']:>6} {pid} {json.dumps(record['delta'])}")

    passed = sum(1 for r in records if r['verdict'] == 'passed')
    report = {'reference': reference, 'audible_db': AUDIBLE_DB,
              'counts': {'passed': passed, 'failed': len(records) - passed},
              'packages': records}
    (Path(work) / 'audio-check.json').write_text(json.dumps(report, indent=2), encoding='utf-8')
    print(f'AUDIO {passed}/{len(records)} moved the sound by {AUDIBLE_DB} dB or more')
    return 0


if __name__ == '__main__':
    sys.exit(main())
