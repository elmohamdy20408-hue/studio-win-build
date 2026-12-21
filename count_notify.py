import pathlib
import re

root = pathlib.Path('crates/concat/src')
call = re.compile(r'\.notify\(')
translated = 0
literal = []
other = []
total = 0
for path in sorted(root.rglob('*.rs')):
    text = path.read_text(errors='replace')
    lines = text.split('\n')
    for number, line in enumerate(lines, 1):
        if not call.search(line):
            continue
        total += 1
        argument = line.split('.notify(', 1)[1].strip()
        if 'I18n' in argument or 'i18n' in argument or 'tr(' in argument:
            translated += 1
        elif argument.startswith('"'):
            literal.append((str(path), number, argument[:100]))
        else:
            other.append((str(path), number, argument[:100]))

print('notify() call sites:', total)
print('  argument from the translation table:', translated)
print('  argument an English literal:', len(literal))
print('  argument something else (built or variable):', len(other))
print()
for item in literal[:40]:
    print('  LITERAL', item[0], item[1], item[2])
print()
for item in other[:20]:
    print('  OTHER  ', item[0], item[1], item[2])
