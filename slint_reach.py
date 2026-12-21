import re
import pathlib
from collections import deque

ui = pathlib.Path('crates/concat/ui')
root = ui / 'app.slint'

imp = re.compile(r'^\s*(?:import\s*\{[^}]*\}\s*from\s*|import\s*|export\s*\{[^}]*\}\s*from\s*|export\s+)?["\']([^"\']+\.slint)["\']', re.M)

seen = {root.resolve()}
queue = deque([root])
while queue:
    here = queue.popleft()
    text = here.read_text(errors='replace')
    for m in imp.finditer(text):
        target = (here.parent / m.group(1)).resolve()
        if target.exists() and target not in seen:
            seen.add(target)
            queue.append(target)

print(f'slint files reachable from app.slint: {len(seen)} of {len(list(ui.rglob("*.slint")))}')

prop = re.compile(r'\b(text|label|title|note|placeholder-text|placeholder)\s*:\s*"([^"]*)"')
english = re.compile(r'[A-Za-z]{2,}\s+[A-Za-z]{2,}')

reach = {}
unreach = {}
for p in sorted(ui.rglob('*.slint')):
    found = []
    for i, line in enumerate(p.read_text(errors='replace').split('\n'), 1):
        if line.strip().startswith('//'):
            continue
        for m in prop.finditer(line):
            value = m.group(2)
            if english.search(value) or re.fullmatch(r'[A-Za-z][A-Za-z ]{3,}', value):
                found.append((i, m.group(1), value))
    if p.resolve() in seen:
        if found:
            reach[str(p.relative_to(ui))] = found
    else:
        if found:
            unreach[str(p.relative_to(ui))] = found

print(f'in the shipped window: {sum(len(v) for v in reach.values())} English literals in {len(reach)} files')
for path, found in sorted(reach.items(), key=lambda kv: -len(kv[1])):
    print(f'{len(found):4}  {path}')
print(f'not reachable from the window: {sum(len(v) for v in unreach.values())} in {len(unreach)} files')
for path, found in sorted(unreach.items(), key=lambda kv: -len(kv[1])):
    print(f'{len(found):4}  {path}')
