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
        # The interface is Arabic, so the first timeline is named in it:
        # the name is written into the document at creation.
        call('project.create', location=str(LOCATION), name=PROJECT.name, language='ar')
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
        if len(sys.argv) > 4 and sys.argv[4] == 'music-duck':
            # A bed on a sound lane of its own, under footage that carries its
            # own sound: the export must step the bed back while the footage
            # plays and let it back up when the footage stops. The footage is
            # cut to 1.5 s of the 3 s timeline so both halves exist in one
            # file, and the bed runs the whole three seconds.
            call('edit.apply', path=str(PROJECT), command={'op': 'trimClip', 'clipId': clip, 'edge': 'end', 'delta': -1.5})
            bed = call('media.import', path=str(PROJECT), file=sys.argv[5])['createdId']
            lane = call('edit.apply', path=str(PROJECT), command={'op': 'addTrack', 'bottom': True})['createdId']
            call('edit.apply', path=str(PROJECT), command={'op': 'addClip', 'mediaId': bed, 'trackId': lane, 'start': 0})
            print('Music ducking fixture: a 220 Hz bed on its own lane under 1.5 s of footage sound')
        if len(sys.argv) > 4 and sys.argv[4] == 'cover':
            # The cover comes from 2.0 s, not from the quarter-in frame the
            # export would otherwise choose, so the run can tell the two
            # apart by comparing the cover with frames taken at each second.
            call('project.setCover', path=str(PROJECT), at=2.0)
            print('Cover fixture: the cover comes from 2.0 s')
        if len(sys.argv) > 4 and sys.argv[4] == 'hide':
            # A part of the picture covered: a rectangle across the middle of
            # the frame, blurred hard enough that what is under it cannot be
            # read. The numbers go through the same updateClip the interface
            # uses, so the document on disk is what a person's project would
            # be, and the check below reads them back out of it.
            call('edit.apply', path=str(PROJECT), command={'op': 'updateClip', 'clipId': clip, 'patch': {'mask': {
                'shape': 'rectangle',
                'x': 0.0,
                'y': 0.0,
                'width': 0.5,
                'height': 0.5,
                'rotation': 0.0,
                'roundness': 0.0,
                'feather': 0.0,
                'invert': False,
                'cover': 0.12,
            }}})
            print('Hide fixture: a blurred rectangle over the middle of the picture')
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
        if len(sys.argv) > 3 and sys.argv[3] == 'warning':
            title = call('edit.apply', path=str(PROJECT), command={'op': 'addTextClip', 'above': True, 'start': 0, 'duration': 3, 'style': {'content': 'دبا كلاسيك ٢٠٢٦ DIBBA', 'fontFamily': 'Studio QA intentionally missing font'}})['createdId']
            print(f'Missing-font fixture title {title}')
        call('project.close', path=str(PROJECT), save=True)
        # The document on disk has to carry the mixing numbers a project made
        # in the app would carry, or they exist only for the tests: a project
        # created through the app's own new-project path, edited, saved, and
        # read back from its own file.
        saved = json.loads((PROJECT / 'concat.json').read_text(encoding='utf-8'))
        ducking = saved.get('ducking')
        wanted = {'depthDb': 12.0, 'attack': 0.25, 'release': 0.4}
        if ducking != wanted:
            raise RuntimeError(f'the saved project does not carry the ducking defaults: {ducking!r}')
        print(f'Saved project carries ducking {ducking}')
        if len(sys.argv) > 4 and sys.argv[4] == 'hide':
            cover = ((saved.get('timelines') or [{}])[0].get('clips') or [{}])[0].get('mask', {}).get('cover')
            if cover != 0.12:
                raise RuntimeError(f'the saved project does not carry the cover: {cover!r}')
            print(f'Saved project carries cover {cover}')
        print(f'Prepared and saved fixture {PROJECT}; timeline clip {clip}')


if __name__ == '__main__':
    main()
