import pathlib
import re
import collections

crates = [
    'concat-host', 'concat-project', 'concat-render', 'concat-effects',
    'concat-speech', 'concat-server', 'concat-api', 'concat-core',
]

literal = re.compile(r'"((?:[^"\\]|\\.){12,})"')
skip = ('log::', 'debug!', 'info!', 'warn!', 'error!', 'trace!', '#[', 'SPDX',
        'expect(', 'assert', 'panic!', 'include_str', 'include_bytes')

per_crate = collections.Counter()
samples = collections.defaultdict(list)

for crate in crates:
    root = pathlib.Path('crates') / crate / 'src'
    if not root.exists():
        continue
    for path in sorted(root.rglob('*.rs')):
        if '/tests/' in str(path):
            continue
        in_tests = False
        for number, line in enumerate(path.read_text(errors='replace').split('\n'), 1):
            if line.strip().startswith('#[cfg(test)]'):
                in_tests = True
            if in_tests:
                continue
            if any(word in line for word in skip):
                continue
            for match in literal.finditer(line):
                value = match.group(1)
                if ' ' not in value:
                    continue
                letters = sum(ch.isalpha() or ch == ' ' for ch in value)
                if letters / max(len(value), 1) < 0.72:
                    continue
                # English only: no Arabic letters.
                if re.search(r'[\u0600-\u06FF]', value):
                    continue
                per_crate[crate] += 1
                if len(samples[crate]) < 4:
                    samples[crate].append((str(path).split('/')[-1], number, value[:80]))

total = sum(per_crate.values())
print('English sentences built in Rust outside the locale table:', total)
for crate, count in per_crate.most_common():
    print(f'{count:5d}  {crate}')
    for name, number, sample in samples[crate]:
        print(f'         {name}:{number}  {sample}')
