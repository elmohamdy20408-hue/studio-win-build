#!/usr/bin/env python3
"""Read the project and the edit log after the window's own button was clicked.

`duration` prints how long the project's timeline is, straight from the file the
window autosaves. `verify` says what the click did: the timeline before and
after, the seconds it saved, and the lines the window wrote to its edit log.
"""
import json
import os
import sys
from pathlib import Path

PROJECT = Path(os.environ['USERPROFILE']) / 'silence-check' / 'Silence Test'
LOG = Path(os.environ['APPDATA']) / 'app.concat.editor' / 'edit-log.jsonl'


def timeline_seconds(folder):
    data = json.loads((Path(folder) / 'concat.json').read_text(encoding='utf-8'))
    longest = 0.0
    for timeline in data.get('timelines') or []:
        for clip in timeline.get('clips') or []:
            longest = max(longest, float(clip.get('start', 0.0)) + float(clip.get('duration', 0.0)))
    return round(longest, 3)


def lines():
    if not LOG.exists():
        return []
    out = []
    for text in LOG.read_text(encoding='utf-8').splitlines():
        text = text.strip()
        if not text:
            continue
        try:
            out.append(json.loads(text))
        except json.JSONDecodeError:
            continue
    return out


def main():
    if sys.argv[1] == 'duration':
        print(timeline_seconds(sys.argv[2] if len(sys.argv) > 2 else PROJECT))
        return 0
    before = float(sys.argv[2])
    after = timeline_seconds(PROJECT)
    cuts = [line for line in lines() if line.get('op') == 'cutSilences']
    result = {
        'before_seconds': before,
        'after_seconds': after,
        'saved_seconds': round(before - after, 3),
        'edit_log_lines': len(lines()),
        'cut_silences_lines': len(cuts),
        'cut_silences_auto': bool(cuts) and bool(cuts[-1].get('auto')),
        'cut_silences_spans': len(((cuts[-1].get('command') or {}).get('spec') or {}).get('spans') or []) if cuts else 0,
        'log_path': str(LOG),
    }
    (Path(os.environ['GITHUB_WORKSPACE']) / 'out' / 'silence-ui.json').write_text(
        json.dumps(result, indent=2), encoding='utf-8')
    print(json.dumps(result, indent=1))
    if not cuts:
        raise SystemExit('the click wrote no cutSilences line')
    if before - after < 15:
        raise SystemExit(f'the timeline only lost {before - after:.3f} s')
    return 0


if __name__ == '__main__':
    sys.exit(main())
