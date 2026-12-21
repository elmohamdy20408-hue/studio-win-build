import pathlib
import re

root = pathlib.Path('crates/concat/src')
call = re.compile(r'\.notify\(')

buckets = {'translated': 0, 'english_literal': 0, 'error_passthrough': 0, 'unknown': 0}
examples = {'english_literal': [], 'error_passthrough': [], 'unknown': []}

for path in sorted(root.rglob('*.rs')):
    lines = path.read_text(errors='replace').split('\n')
    for number, line in enumerate(lines, 1):
        if not call.search(line):
            continue
        argument = line.split('.notify(', 1)[1].strip()
        window = ' '.join(lines[number - 1:number + 2])
        if re.search(r'\b(t|tf)\(', argument) or 'I18n' in argument:
            buckets['translated'] += 1
        elif argument.startswith('"'):
            buckets['english_literal'] += 1
            examples['english_literal'].append((str(path), number, argument[:90]))
        elif re.search(r'error|format!|err\b', argument) or re.search(r'error', window):
            buckets['error_passthrough'] += 1
            examples['error_passthrough'].append((str(path), number, argument[:90] or window.strip()[:90]))
        else:
            buckets['unknown'] += 1
            examples['unknown'].append((str(path), number, argument[:90] or window.strip()[:90]))

for key, value in buckets.items():
    print(f'{key}: {value}')
print()
for key in ('english_literal', 'error_passthrough', 'unknown'):
    print(f'--- {key}')
    for item in examples[key][:12]:
        print('   ', item[0], item[1], item[2])
