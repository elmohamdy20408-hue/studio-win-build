import pathlib
import re
from collections import deque

ui = pathlib.Path('crates/concat/ui')
root = ui / 'app.slint'
imp = re.compile(r'["\']([^"\']+\.slint)["\']')

seen = {root.resolve()}
queue = deque([root])
while queue:
    here = queue.popleft()
    for m in imp.finditer(here.read_text(errors='replace')):
        target = (here.parent / m.group(1)).resolve()
        if target.exists() and target not in seen:
            seen.add(target)
            queue.append(target)

string = re.compile(r'"([^"\\]*(?:\\.[^"\\]*)*)"')
english = re.compile(r'[A-Za-z]{2,}\s+[A-Za-z]{2,}')
skip_line = re.compile(r'^\s*(//|import |export \{|.*@image-url|.*\.ttf|.*\.png|.*\.svg)')

hits = []
for p in sorted(ui.rglob('*.slint')):
    if p.resolve() not in seen:
        continue
    for i, line in enumerate(p.read_text(errors='replace').split('\n'), 1):
        if skip_line.match(line):
            continue
        for m in string.finditer(line):
            before = line[:m.start()]
            # already translated, or a path/format fragment
            if 'I18n.t' in before[-40:] or 'I18n.t1' in before[-40:] or 'I18n.t2' in before[-40:]:
                continue
            value = m.group(1)
            if not english.search(value):
                continue
            hits.append((str(p.relative_to(ui)), i, value))

print(f'English literals not wrapped in I18n in the shipped window: {len(hits)}')
by_file = {}
for path, line, value in hits:
    by_file.setdefault(path, []).append((line, value))
for path, items in sorted(by_file.items(), key=lambda kv: -len(kv[1])):
    print(f'{len(items):4}  {path}')
    for line, value in items[:4]:
        print(f'        {line}: {value[:90]}')
