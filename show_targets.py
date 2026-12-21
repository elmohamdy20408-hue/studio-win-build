import pathlib

targets = [
    ('crates/concat/src/lib.rs', 351),
    ('crates/concat/src/lib.rs', 926),
    ('crates/concat/src/lib.rs', 935),
    ('crates/concat/src/lib.rs', 3140),
    ('crates/concat/src/panes/captions.rs', 247),
    ('crates/concat/src/panes/settings.rs', 447),
    ('crates/concat/src/panes/settings.rs', 484),
    ('crates/concat/src/panes/settings.rs', 526),
    ('crates/concat/src/panes/settings.rs', 763),
    ('crates/concat/src/panes/sounds.rs', 289),
    ('crates/concat/src/panes/sounds.rs', 565),
    ('crates/concat/src/panes/speech.rs', 342),
    ('crates/concat/src/panes/speech.rs', 364),
    ('crates/concat/src/panes/speech.rs', 399),
    ('crates/concat/src/panes/speech.rs', 520),
    ('crates/concat/src/panes/start.rs', 328),
    ('crates/concat/src/panes/start.rs', 333),
    ('crates/concat/src/panes/start.rs', 339),
    ('crates/concat/src/studio/consolidate.rs', 87),
    ('crates/concat/src/studio/consolidate.rs', 94),
    ('crates/concat/src/studio/edit.rs', 361),
    ('crates/concat/src/studio/edit.rs', 385),
    ('crates/concat/src/studio/menus.rs', 463),
    ('crates/concat/src/studio/menus.rs', 480),
    ('crates/concat/src/studio/menus.rs', 487),
    ('crates/concat/src/studio/speech.rs', 252),
]

for path, number in targets:
    lines = pathlib.Path(path).read_text(errors='replace').split('\n')
    print(f'--- {path}:{number}')
    for offset in (-2, -1, 0):
        index = number - 1 + offset
        if 0 <= index < len(lines):
            print(f'   {index + 1}: {lines[index].strip()[:150]}')
