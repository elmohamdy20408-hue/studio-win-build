import pathlib
import re

root = pathlib.Path('crates/concat/src')
call = re.compile(r'\.notify\(')
rows = []
for path in sorted(root.rglob('*.rs')):
    lines = path.read_text(errors='replace').split('\n')
    for number, line in enumerate(lines, 1):
        if not call.search(line):
            continue
        argument = line.split('.notify(', 1)[1].strip()
        if re.search(r'\b(t|tf)\(', argument) or 'I18n' in argument or argument.startswith('"'):
            continue
        window = ' '.join(part.strip() for part in lines[number - 1:number + 2])
        rows.append((str(path), number, window[:160]))

print(len(rows), 'sites that pass something other than a literal or a table key')
for path, number, window in rows:
    print(f'{path}:{number}')
    print(f'    {window}')
