# Anatomy reference QA, 21 Nov 2026

## Scope
16 static educational references, not tracking, medical validation, a complete muscle atlas or external-release approval. Real moving park/traffic camera footage was edited and exported in Elmohamdy Studio. No synthetic graphics were used as the underlying camera footage.

## Per-item evidence
- Rectus: source GLB, rendered PNG, actual GUI, 3-second 1080p24 export and source geometry independently reviewed.
- First seven: triceps, biceps, deltoid, lats, traps, serratus and calf. Independent actual-file review verified 23 hashes, stream metadata, 72 frames/3 seconds, full decode, normal tails, alpha and GUI/project agreement. All seven scoped functional PASS.
- Remaining eight: glute-med v4, glute-min, pec-min, pec-major, quads, hams, glute-max and brachioradialis. Independent actual-file review verified 28 hashes and the same file/GUI checks. All eight scoped functional PASS.
- The old, smaller glute-med v3 is superseded by v4; it is retained as historical evidence, not the final selection.

## Native import route
Anatomy menu opens a 16-button native picker. Bundled assets and credits are materialized under persistent local app data, then imported through the existing media path. No account or network access is needed. Source assets and credits use immutable content-version folders so a later build cannot silently alter an existing project's references. Existing differing files are refused, never overwritten.
Actual triceps and rectus imports were exercised, rectus was placed on a separate higher track over the camera for 0..3 seconds, exported and reopened. Biceps import Undo returned the media count to its prior value. Materialization tests cover all 16 assets, PNG signatures and credits, invalid indexes and no-overwrite behavior. Independent review returned bounded native-integration PASS and supplemental PASS. Review checked the actual export against the earlier manual export (byte- and frame-identical), saved project and media route, all 16 rendered modal labels without clipping, current bundled glute-med v4, callback/error wiring, and immutable no-overwrite code. Unit-test execution was reported rather than independently rerun. Versioned-path rectus import was exercised locally, but the supplemental archive did not independently evidence that path in a project or screenshot. Only triceps, biceps Undo and rectus were individually exercised in the native GUI. Other references retain their per-item export evidence and bundled-asset checks, not a claim of 16 separately exercised picker imports. Existing version folders are intentionally retained, without automatic pruning.

## Known limits and design work
- Multi-head colours have no on-video legend; mappings are in CREDITS.txt.
- Source context colours vary. Five API compositions have no bones/body context; isolated glute-max is especially abstract. Brachioradialis is unilateral, not complete forearm coverage.
- Calf source includes a white floor-like blob beneath the feet.
- Several views crop non-target anatomy. Serratus frontal view mainly shows lateral slips.
- Rectus credits are small, comfortably readable paused only. Full source/license stack remains in the sidecar.
- Historical QA media bins contain similarly named versions. The native route has one current selection per reference and immutable version paths.
- Anatomical accuracy, ShareAlike implications and complete attribution for external use need separate review. No client publishing is approved.

## Evidence location
Development QA is in anatomy-pack-camera; final MP4s are named row17-SLUG-real-camera-v3.mp4, except glute-med v4. The separate native-route export is row17-rectus-real-camera-native-picker.mp4. Private backups contain source delta, actual exports, GUI/project evidence, hashes and generators. No user delivery links are part of this milestone.

## Review reference
Review conversation: https://muse.ai/thread/c97ee448-6a73-46ad-bb92-8c970573ebc9 . The native and supplemental verdicts apply only to the scopes above. They do not add full-pack, clinical, automatic-tracking or external-licensing approval.
