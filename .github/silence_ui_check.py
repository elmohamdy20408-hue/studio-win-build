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


def log_path():
    """The edit log, wherever this build keeps it: settings roam, data stays."""
    candidates = []
    for name in ('LOCALAPPDATA', 'APPDATA'):
        base = os.environ.get(name)
        if base:
            candidates.append(Path(base) / 'app.concat.editor' / 'edit-log.jsonl')
    candidates.append(Path(os.environ['USERPROFILE']) / 'AppData' / 'Local' / 'app.concat.editor' / 'edit-log.jsonl')
    for candidate in candidates:
        if candidate.exists():
            return candidate
    return candidates[0]


def timeline_seconds(folder):
    """How long the project runs: the latest end any clip on it has."""
    data = json.loads((Path(folder) / 'concat.json').read_text(encoding='utf-8'))
    longest = 0.0

    def walk(node):
        nonlocal longest
        if isinstance(node, dict):
            if 'duration' in node and ('start' in node or 'clipId' in node or 'mediaId' in node):
                try:
                    longest = max(longest, float(node.get('start', 0.0)) + float(node['duration']))
                except (TypeError, ValueError):
                    pass
            for item in node.values():
                walk(item)
        elif isinstance(node, list):
            for item in node:
                walk(item)

    walk(data)
    return round(longest, 3)


def lines(path):
    if not path.exists():
        return []
    out = []
    for text in path.read_text(encoding='utf-8').splitlines():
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
    cut_seconds = float(sys.argv[3]) if len(sys.argv) > 3 else timeline_seconds(PROJECT)
    path = log_path()
    every = lines(path)
    cuts = [line for line in every if line.get('op') == 'cutSilences']
    manual = [line for line in every if not line.get('auto')]
    result = {
        'before_seconds': before,
        'after_cut_seconds': cut_seconds,
        'saved_seconds': round(before - cut_seconds, 3),
        'edit_log_path': str(path),
        'edit_log_lines': len(every),
        'cut_silences_lines': len(cuts),
        'cut_silences_auto': bool(cuts) and bool(cuts[-1].get('auto')),
        'cut_silences_spans': len(((cuts[-1].get('command') or {}).get('spec') or {}).get('spans') or []) if cuts else 0,
        'manual_lines': len(manual),
        'manual_ops': [line.get('op') for line in manual][-3:],
        'manual_since_auto': [line.get('sinceAutoEditSeconds') for line in manual][-3:],
    }
    (Path(os.environ['GITHUB_WORKSPACE']) / 'out' / 'silence-ui.json').write_text(
        json.dumps(result, indent=2), encoding='utf-8')
    print(json.dumps(result, indent=1))
    if not cuts:
        raise SystemExit('the cut wrote no cutSilences line')
    if before - cut_seconds < 15:
        raise SystemExit(f'the timeline only lost {before - cut_seconds:.3f} s')
    if not manual:
        raise SystemExit('the edit after the cut was not recorded')
    return 0


if __name__ == '__main__':
    sys.exit(main())
