import re
import pathlib
import collections

roots = [
    pathlib.Path('crates/concat-host/src'),
    pathlib.Path('crates/concat-cli/src'),
    pathlib.Path('crates/concat/src'),
]

literal = re.compile(r'"((?:[^"\\]|\\.){12,})"')
skip_words = ('log::', 'debug!', 'info!', 'warn!', 'error!', 'trace!', '#[', 'SPDX', 'expect(', 'assert', 'panic!')

per_file = collections.Counter()
samples = collections.defaultdict(list)
total = 0
for root in roots:
    for path in sorted(root.rglob('*.rs')):
        text = path.read_text(encoding='utf-8', errors='replace')
        if '/tests/' in str(path) or path.name == 'tests.rs':
            continue
        in_tests = False
        for number, line in enumerate(text.split('\n'), 1):
            if line.strip().startswith('#[cfg(test)]'):
                in_tests = True
            if in_tests:
                continue
            if any(word in line for word in skip_words):
                continue
            for match in literal.finditer(line):
                value = match.group(1)
                # A sentence: has a space and mostly letters.
                if ' ' not in value:
                    continue
                letters = sum(ch.isalpha() or ch == ' ' for ch in value)
                if letters / max(len(value), 1) < 0.7:
                    continue
                total += 1
                per_file[str(path)] += 1
                if len(samples[str(path)]) < 3:
                    samples[str(path)].append((number, value[:90]))

print('candidate English sentences outside the locale table:', total)
for path, count in per_file.most_common(14):
    print(f'{count:4d}  {path}')
    for number, sample in samples[path]:
        print(f'        {number}: {sample}')
