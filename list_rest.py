import pathlib
import re
from collections import deque

ui = pathlib.Path('crates/concat/ui')
root = ui / 'app.slint'
imp = re.compile(r'["\']([^"\']+\.slint)["\']')
seen = {root.resolve()}
q = deque([root])
while q:
    here = q.popleft()
    for m in imp.finditer(here.read_text(errors='replace')):
        t = (here.parent / m.group(1)).resolve()
        if t.exists() and t not in seen:
            seen.add(t)
            q.append(t)

string = re.compile(r'"([^"\\]*(?:\\.[^"\\]*)*)"')
skip = re.compile(r'^\s*(//|import |export \{|.*@image-url|.*\.ttf|.*\.png|.*\.svg)')

for p in sorted(ui.rglob('*.slint')):
    if p.resolve() not in seen or 'software-roadmap' in str(p):
        continue
    for i, line in enumerate(p.read_text(errors='replace').split('\n'), 1):
        if skip.match(line):
            continue
        for m in string.finditer(line):
            if 'I18n.t' in line[:m.start()][-40:]:
                continue
            if not re.search(r'[A-Za-z]{2,}\s+[A-Za-z]{2,}', m.group(1)):
                continue
            print(f'{p.relative_to(ui)}:{i}  {line.strip()[:160]}')
