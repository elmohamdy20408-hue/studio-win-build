#!/usr/bin/env python3
"""Generate the internal source-audit mapping, without vendor-equivalence claims."""
import json
from pathlib import Path
ROOT = Path(__file__).resolve().parents[2]
DATA = ROOT / 'assets/software-library'
GROUPS = [
    ('Professional Video Editing', 'Editable timeline', ['crates/concat/src/studio/placing.rs', 'crates/concat-project/src/commands/clips.rs', 'crates/concat-export/src/lib.rs'], 'Code: media placement, cut commands, export.', 'Gate: full professional workflows are not qualified.'),
    ('Fast Editing & Content Creation', 'Fast first cut', ['crates/concat/src/studio/placing.rs', 'crates/concat/src/panes/captions.rs'], 'Code: ordered multi-clip placement and speech panel.', 'Gap: one-click creative montage and genre detection.'),
    ('Motion Graphics & Animation', 'Motion and reusable graphics', ['crates/concat/src/studio/keyframes.rs', 'crates/concat/src/studio/text.rs', 'crates/concat/src/presets.rs'], 'Code: keyframes, text and preset handling.', 'Gate: complex animation workflows are not qualified.'),
    ('Visual Effects & Compositing', 'Layer and mask controls', ['crates/concat/src/studio/masking.rs', 'crates/concat/src/studio/vision.rs', 'crates/concat/src/studio/chains.rs'], 'Code: clip masks, vision and effect chains.', 'Gate: object tracking and removal require separate proof.'),
    ('Color Grading', 'Colour tools', ['crates/concat/src/grading.rs', 'crates/concat-effects/src/manifest.rs'], 'Evidence: scoped hue-curve and genre-filter exports.', 'Gate: Zone Saturation residual and target looks remain open.'),
    ('Audio Editing & Sound Design', 'Audio editing and recording', ['crates/concat/src/panes/voiceover.rs', 'crates/concat/src/batch_volume.rs', 'crates/concat/src/meters.rs'], 'Code: voice-over panel, levels and meters.', 'Gate: recording and audio workflows need native export QA.'),
    ('3D Modeling, Animation & CGI', '3D requirements', ['crates/concat/src/anatomy.rs'], 'Evidence: static anatomy references only, not 3D modeling.', 'Gap: modeling, rigging and CGI are not qualified.'),
    ('AI Video Production', 'Assisted editing requirements', ['crates/concat/src/studio/vision.rs', 'crates/concat/src/panes/captions.rs'], 'Code: vision and speech controls, not video generation.', 'Gap: generative video and smart creative montage.'),
    ('Mobile Video Editing', 'Mobile requirements', ['crates/concat-android/Cargo.toml', 'crates/concat-mobile/Cargo.toml'], 'Code: Android/mobile project scaffolding only.', 'Gap: tested APK and linked mobile workflows.'),
    ('Production & Workflow Tools', 'Media and delivery workflow', ['crates/concat-media/src/lib.rs', 'crates/concat-export/src/lib.rs', 'crates/concat/src/studio/project_files.rs'], 'Code: media handling, project files and export.', 'Gate: broad encode, broadcast and review workflows unqualified.'),
]

def generate():
    requested = json.loads((DATA / 'requested-programs.json').read_text())
    groups = []
    for n, (category, goal, refs, lead, gate) in enumerate(GROUPS):
        for ref in refs:
            assert (ROOT / ref).is_file(), ref
        groups.append(dict(id=n, category=category, native_goal=goal, source_files=refs,
                           code_or_evidence=lead, remaining_gate=gate,
                           source_audit_only=True, program_equivalence_verified=False))
    by_category = {g['category']: g for g in groups}
    mapped = [dict(id=r['id'], name=r['name'], category_id=by_category[r['category']]['id'],
                   status='not_audited', program_equivalence_verified=False)
              for r in requested['entries']]
    assert [r['id'] for r in mapped] == list(range(1, 81))
    result = dict(title='Native capability map', audit_date='2026-11-21',
                  scope='Internal source audit by requested category. Not a survey of vendor features or program-wide equivalence. Code leads are not qualification evidence. The 80 original entries remain unaudited.',
                  categories=groups, entries=mapped)
    (DATA / 'capability-map.json').write_text(json.dumps(result, indent=2) + '\n')
    ui = ROOT / 'crates/concat/ui/dialogs/software-roadmap.slint'
    s = ui.read_text()
    start = '            // BEGIN generated capability map\n'
    end = '            // END generated capability map\n'
    if start in s:
        a = s.index(start); b = s.index(end, a) + len(end)
        s = s[:a] + s[b:]
    condition = lambda key: '\n                    '.join(
        f'root.category == {g["id"]} ? {json.dumps(g[key])} :' for g in groups[:-1]
    ) + '\n                    ' + json.dumps(groups[-1][key])
    block = start + '''            Rectangle {
                height: 78px;
                background: Theme.field;
                border-radius: 6px;
                VerticalLayout {
                    padding: 10px;
                    spacing: 4px;
                    Text { text: "Native capability map, source audit only"; color: Theme.fg; font-weight: 600; }
                    Text { text: ''' + condition('code_or_evidence') + '''; color: Theme.fg-muted; wrap: word-wrap; }
                    Text { text: ''' + condition('remaining_gate') + '''; color: Theme.fg-muted; wrap: word-wrap; }
                }
            }
''' + end
    marker = '            Text { text: "Each tool needs code,'
    s = s.replace(marker, block + marker)
    ui.write_text(s)
    print('Generated source audit: 10 categories, 80 entries, zero equivalence claims')

if __name__ == '__main__':
    generate()
