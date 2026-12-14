#!/usr/bin/env python3
"""Count what the installed app actually shows, section by section.

The number that matters to a person is what the effects panel lists: an id
that only appears when a harness copies a folder into the profile is not in
the program they installed. This asks the app itself, on a clean profile,
with nothing seeded, and writes the count per kind plus every id it listed.
"""
import json
import os
import socket
import sys
import time
from pathlib import Path

HOST = '127.0.0.1'
PORT = 7420
SETTINGS = Path(os.environ['APPDATA']) / 'app.concat.editor' / 'settings.json'
KINDS = ['audio', 'filter', 'effect', 'transition', 'generator']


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


def main():
    if sys.argv[1] == 'enable':
        if SETTINGS.exists():
            raise RuntimeError('This fixture must run in a fresh Windows profile')
        SETTINGS.parent.mkdir(parents=True, exist_ok=True)
        import secrets
        SETTINGS.write_text(json.dumps({'server': {'enabled': True, 'listen': f'{HOST}:{PORT}',
                                                   'token': secrets.token_urlsafe(32)}}), encoding='utf-8')
        return 0

    out = Path(sys.argv[2])
    out.mkdir(parents=True, exist_ok=True)
    api = Api()
    version = api.call('version')
    everything = api.call('catalogue.list')
    listed = [p for p in (everything or []) if isinstance(p, dict) and p.get('id')]
    by_kind = {}
    for kind in KINDS:
        one = api.call('catalogue.list', kind=kind)
        ids = sorted(p['id'] for p in (one or []) if isinstance(p, dict) and p.get('id'))
        by_kind[kind] = {'shown': len(ids), 'ids': ids}
    counts = {'all': len(listed)}
    counts.update({kind: by_kind[kind]['shown'] for kind in KINDS})
    report = {'version': version, 'counts': counts, 'by_kind': by_kind,
              'everything': sorted(p['id'] for p in listed)}
    (out / 'catalogue-count.json').write_text(json.dumps(report, indent=2), encoding='utf-8')
    print('SHOWN IN THE INSTALLED APP')
    for kind in ['audio', 'filter', 'effect', 'transition', 'generator']:
        print(f'  {kind:<11} {by_kind[kind]["shown"]}')
    print(f'  {"all":<11} {len(listed)}')
    return 0


if __name__ == '__main__':
    sys.exit(main())
