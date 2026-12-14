#!/usr/bin/env python3
"""Prove the editing chords do their job in the window itself.

`seed` builds a one-clip project through the app's loopback API. `test` drives
the same app with real keystrokes - SendKeys into the focused window - and
reads the timeline back after each one, so a chord that is bound but does not
cut is caught here rather than believed.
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
LOCATION = Path(os.environ['USERPROFILE']) / 'keys-check'
PROJECT = LOCATION / 'Keys Test'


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
        self.sock.settimeout(30)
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


def powershell(script):
    done = subprocess.run(['powershell', '-NoProfile', '-NonInteractive', '-Command', script],
                          capture_output=True, text=True)
    if done.returncode != 0:
        raise RuntimeError(f'powershell failed: {done.stderr.strip()[:400]}')
    return done.stdout.strip()


def shot(out, name):
    """The window itself, sized so the timeline is inside the picture.

    A maximized window on a 1024x768 runner puts its timeline under the
    taskbar, which is how the first screenshots showed a playhead and no
    clips. The window is placed above the taskbar and the capture is its own
    rectangle, so what is in the picture is the program.
    """
    powershell(f'''Add-Type -AssemblyName System.Windows.Forms, System.Drawing
Add-Type @"
using System;
using System.Runtime.InteropServices;
public class Win {{
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int c);
  [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr h, IntPtr after, int x, int y, int cx, int cy, uint flags);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [StructLayout(LayoutKind.Sequential)] public struct RECT {{ public int Left; public int Top; public int Right; public int Bottom; }}
}}
"@
$p = Get-Process concat -ErrorAction Stop | Where-Object {{ $_.MainWindowHandle -ne 0 }} | Select-Object -First 1
$h = $p.MainWindowHandle
[Win]::ShowWindow($h, 9) | Out-Null
[Win]::SetWindowPos($h, [IntPtr]::Zero, 0, 0, 1024, 700, 0x0040) | Out-Null
[Win]::SetForegroundWindow($h) | Out-Null
Start-Sleep -Milliseconds 800
$r = New-Object Win+RECT
[Win]::GetWindowRect($h, [ref]$r) | Out-Null
$w = $r.Right - $r.Left
$ht = $r.Bottom - $r.Top
$bmp = New-Object System.Drawing.Bitmap $w, $ht
$g = [System.Drawing.Graphics]::FromImage($bmp)
$g.CopyFromScreen($r.Left, $r.Top, 0, 0, (New-Object System.Drawing.Size $w, $ht))
$bmp.Save("{out}\\{name}.png")
$g.Dispose(); $bmp.Dispose()''')


def send(keys):
    """Put the studio in front and type `keys` into it, as a hand would."""
    powershell(f'''Add-Type -AssemblyName System.Windows.Forms
Add-Type @"
using System;
using System.Runtime.InteropServices;
public class Front {{
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr h, int c);
}}
"@
$p = Get-Process concat -ErrorAction Stop | Where-Object {{ $_.MainWindowHandle -ne 0 }} | Select-Object -First 1
[Front]::ShowWindow($p.MainWindowHandle, 9) | Out-Null
[Front]::SetForegroundWindow($p.MainWindowHandle) | Out-Null
Start-Sleep -Milliseconds 400
[System.Windows.Forms.SendKeys]::SendWait("{keys}")
Start-Sleep -Milliseconds 600''')


def view(api):
    """The open project as the app reports it."""
    return api.call('project.get', path=str(PROJECT))


def document(settle=True):
    """The project as the window last saved it.

    The window keeps its own project and the Automation server keeps its own
    sessions, so the server cannot read the project on screen. The window
    saves 1.5 seconds after every change, so the honest way to see what a
    keystroke did is the document the window wrote.
    """
    path = PROJECT / 'concat.json'
    if settle:
        time.sleep(3.0)
    for _ in range(40):
        if path.is_file():
            try:
                return json.loads(path.read_text(encoding='utf-8'))
            except ValueError:
                pass
        time.sleep(0.25)
    raise RuntimeError('the window wrote no concat.json')


def timeline(doc=None):
    """The active timeline's clips, from the document the window wrote."""
    project = doc if doc is not None else document()
    timelines = project.get('timelines') or []
    active = project.get('activeTimelineId')
    chosen = next((t for t in timelines if t.get('id') == active), timelines[0] if timelines else {})
    out = []
    for clip in chosen.get('clips') or []:
        out.append({
            'id': clip.get('id'),
            'track': clip.get('trackId'),
            'start': round(float(clip.get('start', 0.0)), 3),
            'duration': round(float(clip.get('duration', 0.0)), 3),
            'kind': clip.get('kind'),
        })
    out.sort(key=lambda c: (c['start'], c['duration']))
    return out


def seed(clip):
    api = Api()
    LOCATION.mkdir(parents=True, exist_ok=True)
    if PROJECT.exists():
        import shutil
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
             video={'width': 1920, 'height': 1080, 'rateNum': 30, 'rateDen': 1})
    seeded = timeline(view(api).get('project') or {})
    if len(seeded) != 1:
        raise RuntimeError(f'expected one clip after seeding, found {len(seeded)}')
    api.call('project.close', path=str(PROJECT), save=True)
    print(f'seeded {PROJECT} with {len(seeded)} clip of {seeded[0]["duration"]}s')


def test(out):
    out = Path(out)
    out.mkdir(parents=True, exist_ok=True)
    report = {'project': str(PROJECT), 'steps': []}

    before = timeline()
    report['clips_before'] = before
    shot(out, '10-before')

    # The playhead starts at the top: forty-five frames of thirty is the
    # one-and-a-half second mark, well inside the only clip.
    send('{RIGHT 45}')
    send('^k')
    after_split = timeline()
    report['clips_after_ctrl_k'] = after_split
    shot(out, '11-after-ctrl-k')

    # Into the second clip, then trim its head to the playhead.
    send('{RIGHT 15}')
    before_trim = after_split
    send('+t')
    after_trim = timeline()
    report['clips_before_shift_t'] = before_trim
    report['clips_after_shift_t'] = after_trim
    shot(out, '12-after-shift-t')

    # The bare zoom keys and undo, read back the same way: undo has to put
    # the trim back, and zoom is only asked not to crash the window.
    send('-')
    send('=')
    send('^z')
    after_undo = timeline()
    report['clips_after_ctrl_z'] = after_undo
    shot(out, '13-after-ctrl-z')

    total = lambda clips: round(sum(c['duration'] for c in clips), 3)
    checks = [
        {'name': 'ctrl+k splits the clip',
         'ok': len(before) == 1 and len(after_split) == 2,
         'detail': f"{len(before)} clip(s) before, {len(after_split)} after"},
        {'name': 'shift+t trims at the playhead',
         'ok': total(after_trim) < total(before_trim) and len(after_trim) == len(before_trim),
         'detail': f"total {total(before_trim)}s before, {total(after_trim)}s after"},
        # Undo has to put the trim back, and the split has to still be
        # there: an undo that quietly removed the split instead would look
        # like a pass on the duration alone.
        {'name': 'ctrl+z puts the trim back',
         'ok': (len(after_undo) == len(before_trim) == 2
                and abs(total(after_undo) - total(before_trim)) < 0.05),
         'detail': (f"{len(after_undo)} clip(s) and {total(after_undo)}s after undo; "
                    f"{len(before_trim)} clip(s) and {total(before_trim)}s before the trim")},
    ]
    report['checks'] = checks
    report['passed'] = all(check['ok'] for check in checks)
    (out / 'keys-check.json').write_text(json.dumps(report, indent=2), encoding='utf-8')
    for check in checks:
        print(('PASS ' if check['ok'] else 'FAIL ') + check['name'] + ' — ' + check['detail'])
    print('KEYS ' + ('PASSED' if report['passed'] else 'FAILED'))
    return 0 if report['passed'] else 1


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
        seed(sys.argv[2])
        return 0
    return test(sys.argv[2])


if __name__ == '__main__':
    sys.exit(main())
