#!/usr/bin/env python3
"""One file in, one film out: import, cut silences, colour, captions, export.

Every step is the app's own, asked for through its loopback API on a project
the app created, so nothing here reimplements an edit. The numbers in the
report are read from the files afterwards - the source, the project the app
saved, and the exported film - and not from what any step claimed.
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
LOOK = 'concat.teal-orange'
MODEL = 'large-v3-turbo-q5_0'


def connect():
    for _ in range(120):
        try:
            return socket.create_connection((HOST, PORT), timeout=1)
        except OSError:
            time.sleep(0.5)
    raise TimeoutError('the app never listened on 7420')


class Api:
    def __init__(self):
        token = json.loads(SETTINGS.read_text(encoding='utf-8'))['server']['token']
        self.sock = connect()
        self.wire = self.sock.makefile('rwb')
        self.sock.settimeout(3600)
        self.request_id = 0
        self.call('auth', token=token)

    def call(self, method, allow_error=False, **params):
        self.request_id += 1
        self.wire.write(json.dumps({'jsonrpc': '2.0', 'id': self.request_id,
                                    'method': method, 'params': params}).encode('ascii') + b'\n')
        self.wire.flush()
        while line := self.wire.readline():
            obj = json.loads(line)
            if obj.get('id') != self.request_id:
                continue
            if 'error' in obj:
                if allow_error:
                    return {'error': obj['error']}
                raise RuntimeError(f"{method}: {obj['error'].get('message', 'refused')}")
            return obj['result']
        raise ConnectionError(f'the app closed the connection during {method}')


def seconds(ffprobe, path):
    done = subprocess.run([ffprobe, '-v', 'error', '-show_entries', 'format=duration',
                           '-of', 'default=nw=1:nk=1', str(path)], capture_output=True, text=True)
    text = (done.stdout or '').strip()
    if not text:
        raise RuntimeError(f'no duration for {path}: {done.stderr[:200]}')
    return round(float(text), 3)


def main():
    if sys.argv[1] == 'enable':
        if SETTINGS.exists():
            raise RuntimeError('this fixture must run in a fresh Windows profile')
        SETTINGS.parent.mkdir(parents=True, exist_ok=True)
        import secrets
        SETTINGS.write_text(json.dumps({'server': {'enabled': True, 'listen': f'{HOST}:{PORT}',
                                                   'token': secrets.token_urlsafe(32)}}), encoding='utf-8')
        return 0

    source, location, output, ffmpeg_dir, work = sys.argv[2:7]
    look = sys.argv[7] if len(sys.argv) > 7 else LOOK
    model = sys.argv[8] if len(sys.argv) > 8 else MODEL
    language = sys.argv[9] if len(sys.argv) > 9 else 'en'
    ffprobe = str(Path(ffmpeg_dir) / 'ffprobe.exe')
    os.makedirs(work, exist_ok=True)
    location_path = Path(location)
    project = location_path / 'Pipeline Test'
    api = Api()

    location_path.mkdir(parents=True, exist_ok=True)
    if project.exists():
        import shutil
        shutil.rmtree(project)
    api.call('project.create', location=str(location_path), name=project.name,
             video={'width': 1080, 'height': 1920, 'rateNum': 30, 'rateDen': 1})
    api.call('media.import', path=str(project), file=source)
    view = api.call('project.get', path=str(project))
    media = (view.get('project') or {}).get('media') or []
    if not media:
        raise RuntimeError('the file did not land in the bin')
    track = api.call('edit.apply', path=str(project),
                     command={'op': 'addTrack', 'bottom': True})['createdId']
    clip = api.call('edit.apply', path=str(project),
                    command={'op': 'addClip', 'mediaId': media[-1]['id'],
                             'trackId': track, 'start': 0})['createdId']
    print('imported: ' + clip)

    # The frame is filled: every piece of the take covers it, cut at the
    # edges that overhang, never stretched. On media that already matches the
    # frame this changes nothing, so it is asked for every time rather than
    # guessed at from the shapes.
    project_view = api.call('project.get', path=str(project)).get('project') or {}
    placed = []
    for timeline in project_view.get('timelines') or []:
        placed.extend(timeline.get('clips') or [])
    fills = [{'op': 'frameClip', 'clipId': piece['id'], 'framing': 'fill', 'at': 0}
             for piece in placed if piece.get('kind') in (None, 'video')]
    if fills:
        api.call('edit.apply', path=str(project), command={'op': 'batch', 'commands': fills})
    print(f'framing: fill on {len(fills)} clip(s)')

    before = seconds(ffprobe, source)
    cut = api.call('silence.cut', path=str(project), clipId=clip)
    print('silence.cut: ' + json.dumps({k: cut[k] for k in ('count', 'removedSeconds', 'durationAfter')}))

    api.call('edit.apply', path=str(project),
             command={'op': 'updateClip', 'clipId': clip,
                      'patch': {'filters': [{'id': look, 'params': {}, 'enabled': True}]}})
    print('look: ' + look)

    captions = api.call('captions.run', path=str(project), clipId=clip,
                        modelId=model, language=language)
    print('captions.run: ' + json.dumps({k: captions[k] for k in
                                         ('model', 'downloaded', 'segments', 'captions')}))

    started = api.call('export.run', path=str(project), output=output,
                       crf=23, preset='veryfast', width=1080, height=1920)
    job = started['job'] if isinstance(started, dict) else ''
    deadline = time.time() + 3600
    while time.time() < deadline:
        status = api.call('export.status', job=job)
        state = (status or {}).get('state')
        if state == 'done':
            break
        if state in ('failed', 'cancelled'):
            raise RuntimeError(f"export {state}: {(status or {}).get('error')}")
        time.sleep(2)
    else:
        raise RuntimeError('the export never finished')

    film = seconds(ffprobe, output)
    report = {
        'source': source,
        'project': str(project),
        'output': output,
        'minutes_in': round(before / 60.0, 3),
        'minutes_out': round(film / 60.0, 3),
        'minutes_saved': round((before - film) / 60.0, 3),
        'silences': cut['count'],
        'silence_seconds_removed': round(cut['removedSeconds'], 3),
        'look': look,
        'captions_model': captions['model'],
        'captions_model_downloaded': captions['downloaded'],
        'captions': captions['captions'],
        'caption_lines': captions['text'],
        'source_seconds': before,
        'output_seconds': film,
    }
    reference_path = os.environ.get('CAPTION_REFERENCE')
    if reference_path:
        reference = json.loads(Path(reference_path).read_text(encoding='utf-8-sig'))
        normal = lambda line: re.findall(r"[a-z0-9]+", line.lower())
        report['expected_caption_lines'] = reference
        report['captions_match_reference'] = (
            captions['captions'] == len(reference) and
            list(map(normal, captions['text'])) == list(map(normal, reference))
        )
    (Path(work) / 'pipeline.json').write_text(json.dumps(report, indent=2), encoding='utf-8')
    if reference_path and not report['captions_match_reference']:
        print('Caption mismatch: ' + json.dumps(report['caption_lines']))
        return 1
    print(json.dumps({k: report[k] for k in
                      ('minutes_in', 'minutes_out', 'minutes_saved', 'silences',
                       'silence_seconds_removed', 'look', 'captions', 'captions_model_downloaded')},
                     indent=1))
    return 0


if __name__ == '__main__':
    sys.exit(main())
