#!/usr/bin/env python3
"""Seed a disposable export fixture through the running app's loopback API."""
import json
import os
from pathlib import Path
import secrets
import socket
import sys
import time

HOST = '127.0.0.1'
PORT = 7420
SETTINGS = Path(os.environ['APPDATA']) / 'app.concat.editor' / 'settings.json'
LOCATION = Path(os.environ['USERPROFILE']) / 'gui-export'
PROJECT = LOCATION / 'Export Test'


def connect():
    for _ in range(80):
        try:
            return socket.create_connection((HOST, PORT), timeout=1)
        except OSError:
            time.sleep(0.5)
    raise TimeoutError('App loopback API never listened on 7420')


def main():
    if sys.argv[1] == 'enable':
        if SETTINGS.exists():
            raise RuntimeError('This fixture must run in a fresh Windows profile')
        SETTINGS.parent.mkdir(parents=True, exist_ok=True)
        LOCATION.mkdir(parents=True, exist_ok=True)
        SETTINGS.write_text(json.dumps({'server': {'enabled': True, 'listen': f'{HOST}:{PORT}', 'token': secrets.token_urlsafe(32)}}), encoding='utf-8')
        return
    token = json.loads(SETTINGS.read_text(encoding='utf-8'))['server']['token']
    with connect() as sock, sock.makefile('rwb') as wire:
        sock.settimeout(30)
        request_id = 0

        def call(method, **params):
            nonlocal request_id
            request_id += 1
            wire.write(json.dumps({'jsonrpc': '2.0', 'id': request_id, 'method': method, 'params': params}).encode('ascii') + b'\n')
            wire.flush()
            while line := wire.readline():
                obj = json.loads(line)
                if obj.get('id') != request_id:
                    continue
                if 'error' in obj:
                    message = 'authentication refused' if method == 'auth' else obj['error'].get('message', 'API request refused')
                    raise RuntimeError(f'{method}: {message}')
                return obj['result']
            raise ConnectionError(f'App closed the connection during {method}')

        call('auth', token=token)
        call('project.create', location=str(LOCATION), name=PROJECT.name)
        media = call('media.import', path=str(PROJECT), file=sys.argv[2])['createdId']
        track = call('edit.apply', path=str(PROJECT), command={'op': 'addTrack', 'bottom': True})['createdId']
        clip = call('edit.apply', path=str(PROJECT), command={'op': 'addClip', 'mediaId': media, 'trackId': track, 'start': 0})['createdId']
        if len(sys.argv) > 4 and sys.argv[4] in ('portrait-mix', 'portrait-40-real'):
            long = sys.argv[4] == 'portrait-40-real'
            length = 40 if long else 3
            call('project.setVideo', path=str(PROJECT), video={'width': 1080, 'height': 1920, 'rateNum': 30, 'rateDen': 1})
            call('edit.apply', path=str(PROJECT), command={'op': 'trimClip', 'clipId': clip, 'edge': 'start', 'delta': 0.5})
            call('edit.apply', path=str(PROJECT), command={'op': 'moveClips', 'moves': [{'clipId': clip, 'trackId': track, 'start': 0}]})
            call('edit.apply', path=str(PROJECT), command={'op': 'updateClip', 'clipId': clip, 'patch': {'fadeIn': 0.8, 'fadeOut': 0.8}})
            overlay = call('media.import', path=str(PROJECT), file=sys.argv[5])['createdId']
            upper = call('edit.apply', path=str(PROJECT), command={'op': 'addTrack', 'bottom': False})['createdId']
            over = call('edit.apply', path=str(PROJECT), command={'op': 'addClip', 'mediaId': overlay, 'trackId': upper, 'start': 0})['createdId']
            call('edit.apply', path=str(PROJECT), command={'op': 'updateClip', 'clipId': over, 'patch': {'opacity': 0.35, 'muted': True}})
            call('edit.apply', path=str(PROJECT), command={'op': 'addTextClip', 'above': True, 'start': 0, 'duration': length, 'style': {'content': ('(c) copyright 2008, Blender Foundation / www.bigbuckbunny.org' if long else 'STUDIO QA 2026'), 'fontFamily': 'Arial', 'fontSize': (0.035 if long else 0.09), 'maxWidth': 0.90}, 'offsetY': (0.35 if long else 0)})
            print('Portrait fixture: trimmed footage, two blended video tracks, text overlay and audio fades')
        if len(sys.argv) > 4 and sys.argv[4] == 'shader-refusal':
            call('edit.apply', path=str(PROJECT), command={'op': 'updateClip', 'clipId': clip, 'patch': {'videoEffects': [{'id': 'concat.mono', 'params': {}}]}})
            print('CPU refusal fixture: enabled concat.mono shader')
        if len(sys.argv) > 4 and sys.argv[4] == 'transition-refusal':
            second = call('edit.apply', path=str(PROJECT), command={'op': 'addClip', 'mediaId': media, 'trackId': track, 'start': 3})['createdId']
            call('edit.apply', path=str(PROJECT), command={'op': 'updateClip', 'clipId': second, 'patch': {'transitionIn': {'id': 'concat.push', 'duration': 0.5}}})
            print('CPU refusal fixture: enabled concat.push transition')
        if len(sys.argv) > 4 and sys.argv[4] == 'arabic-default':
            title = call('edit.apply', path=str(PROJECT), command={'op': 'addTextClip', 'above': True, 'start': 0, 'duration': 3, 'style': {'content': 'دبا كلاسيك ٢٠٢٦'}})['createdId']
            print(f'Automatic Arabic title {title}: fontFamily omitted')
        if len(sys.argv) > 4 and sys.argv[4] == 'graded':
            call('edit.apply', path=str(PROJECT), command={'op': 'updateClip', 'clipId': clip, 'patch': {'videoEffects': [{'id': 'concat.adjust', 'params': {
                'exposure': 0.9, 'contrast': 40.0, 'saturation': 45.0,
                'temperature': 4800.0, 'tint': 8.0, 'gain.m': 0.25}}]}})
            # No Sharpen here on purpose: this export is timed, and the
            # unsharp mask is the one knob that costs nine taps a pixel.
            print('Graded fixture: concat.adjust enabled on the clip, without Sharpen')
        if len(sys.argv) > 3 and sys.argv[3] == 'warning':
            title = call('edit.apply', path=str(PROJECT), command={'op': 'addTextClip', 'above': True, 'start': 0, 'duration': 3, 'style': {'content': 'دبا كلاسيك ٢٠٢٦ DIBBA', 'fontFamily': 'Studio QA intentionally missing font'}})['createdId']
            print(f'Missing-font fixture title {title}')
        call('project.close', path=str(PROJECT), save=True)
        if len(sys.argv) > 4 and sys.argv[4] == 'graded':
            # The same picture with no grade at all, so the export that does
            # carry one can be measured against it rather than asserted about.
            plain = LOCATION / 'Export Plain'
            call('project.create', location=str(LOCATION), name=plain.name)
            plain_media = call('media.import', path=str(plain), file=sys.argv[2])['createdId']
            plain_track = call('edit.apply', path=str(plain), command={'op': 'addTrack', 'bottom': True})['createdId']
            call('edit.apply', path=str(plain), command={'op': 'addClip', 'mediaId': plain_media, 'trackId': plain_track, 'start': 0})
            call('project.close', path=str(plain), save=True)
            print(f'Plain twin without the grade: {plain}')
        print(f'Prepared and saved fixture {PROJECT}; timeline clip {clip}')


if __name__ == '__main__':
    main()
