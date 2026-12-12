# Track role metadata, stage 1 prototype

Status: prototype, not a release or qualified inventory row. The bounded native artifact review passed. The latest role-source review passed with three technical conditions; their documentation/test followup is recorded below and awaits the next independent read.

## Scope

An optional track label only. It never chooses a destination, changes media classification, routes clips, changes track visibility/mute/lock, or affects export. Duplicate labels are legal. There is no role registry and no new duplicate-track command.

Storage uses the existing track extension map under `elmohamdyTrackRole`. Imported values remain intact, including malformed JSON types and invalid text. A typed accessor returns Absent, Label or Unrecognized. Unrecognized values are never shown raw. A valid imported value with boundary whitespace displays trimmed but is not rewritten by loading or saving.

## Commands

- `SetTrackRole { trackId, role: String }` requires a string. Missing, null and misspelled `role` fields reject during command parsing. Validation happens before lookup or mutation. Boundary spaces are trimmed for an explicit set; boundary controls and line breaks are rejected. Setting the exact stored value is a no-op and keeps Redo.
- `ClearTrackRole { trackId }` explicitly removes only the extension key. Clearing an absent role is a no-op. This is never inferred from a missing set field.
- IDs are resolved within the active timeline, matching existing track commands. A missing track is a no-op after set-label validation.
- Both commands are edits, not view state. Undo/Redo preserve the exact previous JSON value, even malformed imported metadata. Batch failures remain atomic through the existing staged batch path.

New engines advertise `track-role-metadata-v1` through the existing API capability list. Callers must check this or the generated command schema before attempting role edits. Old engines do not execute these commands.

## Text policy

The category table is pinned to `unicode-properties = 0.1.4`, general-category only, using its Unicode 17 data.

- Trim boundary Unicode spaces, with no normalization or truncation. Controls and line breaks at boundaries reject just as they do inside the input.
- Retain 1 to 80 Unicode scalar values after trimming.
- Allow only Unicode Letter, Mark, Number, Punctuation, Symbol and SpaceSeparator categories, plus U+200C, U+200D, U+200E, U+200F and U+061C. Private-use and unassigned characters are rejected.
- Reject every Unicode17 Default_Ignorable_Code_Point except those five permitted format marks. The generated27ranges contain4174codepoints, from https://www.unicode.org/Public/17.0.0/ucd/DerivedCoreProperties.txt . The data license travels in unicode-data-LICENSE.txt.
- Reject U+2800 braille blank explicitly, including next to letters. Bidi embeddings/overrides, isolates, line/paragraph separators and controls are rejected.
- Reject those forbidden characters anywhere in the original input, including at the boundaries.
- Require a Unicode Letter or Number, excluding U+0640 tatweel as the only qualifying letter. Marks, emoji, joiners and punctuation alone do not qualify.
- Arabic marks and joining controls can accompany actual letters. NFC and NFD remain distinct, by design.

The native editor keeps rejected input open and shows a validation error. Cancel does not apply a command. Clear is a separate button. The popup opens above the track controls so it fits the tested narrow window. Long labels are elided in the header but remain whole in the editor and saved document.

## Local evidence

Evidence lives outside the repository under `/code/qa/track-role-native-20261122`.

- Core suite after the review correction: 265 passing tests. This includes role tests for Unicode vectors, parsing, exact history, no-op Redo, foreign JSON preservation, flat/multitimeline precedence, active-timeline scope, duplicate labels, independent project copies and atomic batch rejection.
- API: 28 passing tests, including invalid-label nonmutation, valid save/reload, structured parse refusals and successful following requests. The updated schema-enabled28-test suite also passed.
- Server: 29 passing default-feature tests, including invalid role requests followed by version calls on the same authenticated TCP connection. The optional gRPC suite now passes31tests after a normal free fetch of the pinned dependencies; Cargo.lock is unchanged.
- App: 187 passing tests. Native application build passed.
- Native English and mixed Arabic/English Set/Clear, exact saved Undo/Redo and reopen comparisons passed. No other project field changed beyond the role in the active timeline and its flat mirror.
- Invalid and overlong drafts remained open without changing the saved document. An 80-scalar label was saved whole and visually checked in a 1050x740 window. Its popup fit and its header label elided without covering the switches.
- Two actual native 1920x1080, 24fps, 4-second H.264/AAC real-camera exports with and without metadata decoded to identical full RGB and PCM byte streams, with empty decode error output. A third export from the final build is checked in the accompanying QA bundle.

## Compatibility caveats

The actual previous 2cb9c08 engine binary was checked in headless mode against a cloned role-bearing project. It rejected both new command variants with structured invalid errors, answered the next call on the same connection, and saved the whole document exactly unchanged.

That is not a claim about every old build. The native application interprets its UI files at runtime. An old executable mixed with the newly edited UI crashed from mismatched interface types before saving. Keep every executable with its matching UI/source version. A bare executable is not a standalone distribution.

No speaker audition was possible because this environment has no native audio output device. Decoded audio comparisons are evidence of output equivalence, not listening tests.

## MCP schema-size correction, pending review

Historical actual tool lists measured167624total/66756edit_apply at2cb9c08,168079/67211 at a174d82, and168303/67435 after the role review correction. They exceeded the unchanged160000total/64000per-tool limits. No limit was raised.

A separate MCP-only change factors logically redundant constraints without changing the API wire types. A string, boolean or null type implied by const/enum is omitted; an object type and required names common to every oneOf/anyOf branch move to the union parent. Numeric enum types remain untouched. Traversal follows schema keywords, never default/example data. Every input description, default, example and title remains unchanged. Tool-level prose is shortened separately, preserving its facts and limits. No new references are introduced.

The actual rebuilt draft tool list is below both original budgets. MCP14tests pass, including existing sample roundtrips, negative requests, annotation preservation across all45tools and factoring idempotence. Independent Draft2020-12 validation compared6615old/new cases:1710accepted,4905rejected,zero differences. This is strong bounded regression evidence, not a formal proof or certification of every MCP client. Independent review of factoring and all tool-help rewrites remains pending.

## Review correction, November22 03:48 Cairo

Claude reviewed actual earlier source and returned FIX: Hangul fillers and other default-ignorable letters could satisfy the Letter/Number requirement while appearing blank. The correction uses the normative Unicode17 property ranges and allowlist above. Local suites now pass: core265/API28/server29/app187, plus native build. The actual native A+U3164 draft was copied back byte-exact, rejected with a visible retained-draft error, then canceled; save left the project byte-identical. An A plus79combining-acute-marks label was saved whole at80scalars. Its popup and header stayed within bounds at1400x900. A new actual native export from the corrected build has96frames,4.000seconds,1920x1080H264/AAC; full decoded RGB SHA f9ea647cad363ac1c51222239772aef3e850fde49f287e680c7548b5fec436fe and PCM SHA274ed3a8bc0af06eb26efc6aac741d7d7fa2c567c688e818f948116be95473ad exactly match the earlier no-role baseline. Opening, cut47/48 and tail95 pixels were inspected. No speaker audition claim. Current source was resubmitted to Claude03:43.

Raw API project JSON retains imported unknown metadata; consumers must escape untrusted strings rather than rendering raw markup. No copy-track/timeline command exists in this stage. Independent project-copy and serialization tests are not claims about a new duplication feature.

## Remaining gate

Obtain independent review of the final implementation, text policy, UI screenshots, exact document comparisons and actual exports. The earlier 02:24 code request predates the final UI, Unicode-table and API capability changes. No routing, release, client publication, inventory count or GitHub push is authorized by this note.

## Source-review followup, November22 04:57 Cairo

Claude source review was CONDITIONAL, not an artifact or release approval. It found a vacuous Null save assertion: JSON indexing alone cannot distinguish a missing key from a stored null. Both flat and timeline assertions now require object.get(KEY)==Some(value), covering key presence even for Null. New tests sweep every Unicode scalar, count4174default-ignorable codepoints, verify a Unicode17 Sidetic letter against the official Unicode utilities, cover allowed boundary/repeated marks, inactive-target no-ops, rejected-set mint preservation, and sorted-map ordering. The host-target cargo feature tree now completed; preserve_order is absent. The generator in scripts checks the exact pinned upstream SHA and regenerates the27ranges byte-for-byte. The license sidecar is retained; no REUSE/deny checker is configured or available here, so no such checker pass is claimed.

The current native single-line field converts pasted VO plus newline to VO plus space before invoking the command. Copy-back confirms the actual draft; explicit Apply stores VO after core trimming. One Undo and save restore the entire previous document byte-for-byte. Direct API/core commands still reject raw newline. The GUI does not promise the same treatment for every platform clipboard implementation.

A malformed timeline containing duplicate track ids is not treated as a role registry: Set/Clear edits the first matching track, like the existing find path. RemoveTrack retains its separate existing remove-all-matches behavior. This edge is documented, not a new duplication feature. Visually identical labels, mixed-script order, repeated permitted marks and no normalization remain stage-one limitations. Native labels do not choose identity or routing; no direction-isolation implementation or certification of every bidi combination is claimed. Valid-looking imported boundary spaces display trimmed but are only rewritten by an explicit edit. Variation selectors and emoji tag sequences are rejected, including otherwise useful variants such as A plus a VS16 heart.

MCP followup fixes copyable codec/file/Bezier identifiers and the reviewed semantic wording. Compatibility option ELMOHAMDY_MCP_EXPLICIT_ENUM_TYPES=1 retains enum/const types while keeping object-union factoring; its larger payload is measured separately and does not claim the optimized context budget or certification of any untested converter. Default mode keeps the original unchanged budgets. Added overlap, ref-branch, fallback, old-draft-key detection and identifier regression tests. Input annotations remain intact. Workspace-wide fmt check still fails on existing unformatted files; formatting is confined to the touched Rust files rather than a whole-repository rewrite. Clippy of project/API/MCP libs and tests completed with warnings, not a zero-warning or whole-workspace claim.


## MCP second followup, November22 05:16 Cairo

The second Claude read returned CONDITIONAL PASS for supplied source only, not final GUI/export or client approval. Remaining wording is now clarified. Actual ClearTextStyles code clears a range only when both bounds are supplied; otherwise it clears every run. The existing core test now also proves each single-omitted-bound case.

Both schema modes now sweep all45tools for annotation preservation and idempotence. A structural guard checks fallback literal types and permits only object type/required constraints to move. A focused test covers a common required name already present at the parent, without duplication or loss. The unchanged optimized-budget test constructs compact mode explicitly and requires both setTrackRole and clearTrackRole variants to be present.

Actual rebuilt native wire measurements, using the exact Rust-serialized UTF8 tool objects: compact159323total/63658edit_apply; enum-type fallback163195/65882. Compact headroom is677total/342for edit_apply; fallback exceeds the optimized caps. Both modes include the role commands. ELMOHAMDY_MCP_EXPLICIT_ENUM_TYPES enables fallback only when its value is exactly1; unset and all other values select compact mode. Startup logs report the selected mode and that object-union factoring remains enabled. This fallback does not promise explicit types on union branches or compatibility with any specific real client.

Latest local suites: core269/API28/MCP20/app187, native build passing. Scoped project/API/MCP clippy completed with warnings. A second independent Draft2020-12 seed913117compares6615cases per mode,1724accepted/4891rejected,zero differences and all45annotation sets preserved. Earlier seed371116also had6615comparisons per mode,1710accepted/4905rejected. These are two bounded samples, not a proof. Final helper review remains pending, with no release, inventory count or client-compatibility claim.


## Independent source verdict, November22 05:18 Cairo

Claude returned PASS for the supplied MCP factoring/fallback/help source, with no source defect found. This closes that source gate only. It does not approve a release, inventory row or any real client. Track-role source remains CONDITIONAL PASS: add independent category spot checks and single-scalar coverage, note surrogate skipping, and provide complete API-clear/capability evidence. Native GUI/export artifact review is still outstanding. No known release readiness is claimed.


## Role source followup, November22 06:08 Cairo

Added 48 explicit policy vectors, with all 48 categories checked against the pinned official Unicode 17 UnicodeData bytes, independently of unicode-properties. The checker is scripts/check-track-role-spot-checks.py and the test table is docs/track-role-unicode17-spot-checks.tsv. The Unicode 17 UAX44 default General_Category is Cn for unlisted entries. The existing all-scalar test now checks single-character labels too and explains why Rust skips surrogate codepoints.

Correction to an earlier status report: the API test did not previously cover Clear after reopening. The earlier claim was wrong. This followup actually adds Clear, exact restoration of the original project, save/close/reopen and absent-role/history assertions. The retained id/path values are now genuinely used. API 28 / core 270 / MCP 20 pass with these changes.

The capability track-role-metadata-v1 is intentionally advertised by the development API version response so callers can check support before sending new commands. It is not a release announcement or a claim about old engines. The MCP concat_version handler forwards version capabilities and adds its route; an actual native headless call includes the role capability. Its help already says capabilities and recommends calling first when features are uncertain.

Additional actual native clipboard case: pasting VO, newline, X yields the exact visible/copied draft VO X; explicit Apply saves VO X. One Undo/save restores the previous full document byte-exact. Direct API VO+newline+X rejects. Thus a multiline paste can be joined to spaces by this single-line field before validation. This is a documented difference between the tested GUI and API, not a promise about every clipboard/platform. Draft and applied screenshots were visually inspected. No source media/range or other project field changed.


## Bounded reviews and policy followup, November 22, 07:25 Cairo

Muse verified the actual 13,604,498-byte native-role archive and all 51 hash-covered payloads. Its artifact verdict is PASS for those native saved documents, GUI cases and exports. The earlier trailing-newline clipboard case is distinct from the later interior-newline case. No ear audition, current-source approval, real-client certification, release or inventory qualification follows.

Claude read the frozen b2f8f88 role source and returned PASS with three technical conditions. It did not execute tests. This followup addresses the conditions as follows, subject to another independent read:

- The exhaustive single-scalar sweep is a validator self-consistency check against the same `unicode-properties` category implementation. It is not an independent verification of that library's full Unicode table. The 48 explicit spot vectors provide sparse independent official-data coverage, not complete independent category coverage.
- The Rust TSV test checks the explicit product-policy booleans against the validator. The Python checker separately checks categories and available names against the SHA-pinned official Unicode 17 file. Neither one replaces the other. There is no checked-in CI workflow or recurring checker hook in this repository. The checker is a manual QA step, rerun for this followup with all 48 cases passing. Changes to the vectors or Unicode dependency require both this provenance check and the Rust policy tests before review; no automated CI enforcement is claimed.
- `track-role-metadata-v1` promises the documented optional role storage, explicit Set/Clear commands, exact undoable prior-value preservation and stage-one text policy. A build must not advertise it if those operations or their documented behavior are unavailable. The current API compiles that implementation unconditionally. A future partial implementation must omit the capability until it meets the contract.
- An incompatible command/storage shape or change to the promised validation or edit semantics requires a new capability identifier, such as v2. Merely adding v2 must not imply v1 support: advertise both only when both contracts are actually supported. Internal refactoring and additional tests that preserve the contract do not require a bump. A new identifier is not a release announcement or evidence of compatibility with an old engine.
- MCP forwards the selected backend's capability list rather than inventing role support for an older server. A new unit test checks both schema modes against absent role support and a list containing role plus an unknown future capability. Structured and text replies must preserve the backend data exactly, adding only route metadata. This is a forwarding regression test, not execution against every old engine.

The copyable `concat_version` input sample remains an empty object; adding a response capability does not alter that input. No tracked JSON golden version fixture was found. The API capability test and actual native headless response already include the role string. The unchanged schema budget test requires both role commands to be present and keeps the 160000/64000 limits. It passes after this followup. Latest actual optional-reason wire measurements remain 159312 total and 63647 edit_apply bytes in compact mode; fallback remains separately measured and exceeds those optimized caps.

Current local suites are core279/API28/MCP22. Scoped project/API/MCP clippy passes with existing warnings. This followup changes only documentation and a test; it is not a new native-build/export claim. All previous GUI, audio-device, clipboard, imported-value, Unicode, compatibility and publication limits remain.
