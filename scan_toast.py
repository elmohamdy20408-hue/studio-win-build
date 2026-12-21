import pathlib
import re

for root in ['crates/concat/src', 'crates/concat-host/src']:
    for path in pathlib.Path(root).rglob('*.rs'):
        for number, line in enumerate(path.read_text(errors='replace').split('\n'), 1):
            if 'toast' in line and ('=' in line or 'fn ' in line):
                print(f'{path}:{number}: {line.strip()[:130]}')
