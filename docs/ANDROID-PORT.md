# The phone app: what exists, what is ported, what is proved

Written 31 Dec 2026 against `origin/windows-cpu-threads`. Every number below
was produced by running something against that tree, not remembered. An
earlier version of this file was written against the default branch, whose
layout is `src/crates`; this branch has `crates/` at the root and no `src/`
at all, and the first archive was wrong for exactly that reason.

## The layout this branch uses

    Cargo.toml, crates/*            the workspace, at the root
    crates/concat/locales/          26 locale files, en.json 1,216 keys before this work
    scripts/                        no locales.py here before; this branch adds one

The Android app therefore reads `../Cargo.toml` for the version and
`../crates/concat/locales` for the words. Both paths are patched in
`android-native/app/build.gradle.kts`, and `android-native/build-rust.sh` now
treats the repository root as the workspace.

## The two trees

| | this branch (0.2.9, Rust 1.93.1) | upstream `jub0t/concat` (0.2.15, Rust 1.95) |
|---|---|---|
| phone app | `crates/concat-android`, a Slint window packed by cargo-apk, shell in `crates/concat/ui/phone/` | `android-native/`, 64 files of Kotlin + Jetpack Compose |
| engine bridge | `crates/concat-mobile`, 3 files, 1,332 lines, 15 public functions | 7 files, 3,348 lines: the same surface plus a JSON `EditorApi.call`, `Preview`, `ApiEvents`, phone voice, keep-awake |
| CI | no phone workflow | `mobile.yml`, 90-minute job, emulator smoke on API 30 and 35 |

Upstream replaced the Slint phone shell with the Compose app. This branch is on
the path it left behind.

## What the phone build costs, from upstream's own CI

The link is the wall: "linking the engine in one codegen unit comes close to
the runner's memory at its peak ... the runner itself was killed mid-build", so
the job adds a 12GB swap file to a 16GB ubuntu-24.04 runner. 90-minute
timeout. FFmpeg for the ABI built from source and cached. The APK that ships is
arm64; x86_64 is built only for the emulators, because under ARM translation
ONNX Runtime's CPU detection crashes as the library loads. No phone build
passes unless it starts on an emulator, which needs KVM.

This environment has 2GB of memory, one core, no swap, no KVM and no git
credentials. So: no APK is built here, and none is claimed.

## The words, which is what this branch adds

The Compose app asks for 291 `R.string` keys. Against this branch's English
table, 207 of them were missing - and they were the whole gap: `locales.py`
reported exactly those 207 as "no English" and exited 1 before the merge, and
reports 0 and exits 0 after it.

The merge is additive by construction and proved so against this branch:

    files            26
    modified values   0
    removed keys      0
    added keys    13702   (527 per locale, from upstream's table)
    en.json       1216 -> 1743 keys

Where our value and upstream's differ, ours won: 48 keys in English and 66 in
Arabic, and they are the brand ("Elmohamdy Studio" against "Concat") and our
own fuller wording of the same controls. None is a missing translation.

What the merge does not fix, and did not touch: the non-English files are still
missing 244 of this branch's own newer keys each (anatomy, automaticEdit,
transcript, tray and the rest). The list is byte-identical before and after the
merge, so it is pre-existing and unrelated.

## Stage 1: the shell, which builds without the engine

`android-native/` is upstream's app as it is, with three changes: the launcher
label reads "Elmohamdy Studio"; the version comes from `../Cargo.toml` and the
words from `../crates/concat/locales`; and nothing else. The package stays
`app.concat.editor` so it installs over the Slint app as an update.

It builds with Gradle alone on the in-memory `FakeEngineBridge` - upstream's
own arrangement, where the native bridge is compiled in only when the UniFFI
bindings folder exists. So stage 1 needs no Rust, no NDK compile and no 16GB.
It proves the UI compiles here, the APK signs, installs and starts. It edits
nothing, and it ships to nobody.

## Stage 2: the engine, and the scripts that are missing here

This branch has none of the Android build scripts: `mobile-env.sh`,
`ffmpeg-mobile.sh`, `android-libs.sh`, `ci/smoke-android.sh` and
`ci/check-16k-pages.py` are all absent. They exist on the default branch under
`src/scripts/` and `scripts/ci/`, written for the `src/` layout, and have to be
ported with their paths corrected before the engine can be built for a phone.

The FFmpeg piece is already made: `ffmpeg-android-aarch64.tar.gz` in Drive,
9 Nov, 13MB, extracted and checked - LIBAVCODEC 62 (FFmpeg 8.x),
target-os=android, arch aarch64 cpu armv8-a, `--enable-jni --enable-mediacodec`,
static archives for avcodec/avformat/avutil/avfilter/avdevice/swscale/
swresample, built with `-Wl,-z,max-page-size=16384`.

## Captions on a phone

Upstream transcribes on the device: whisper models download on first use
(`ModelStore`, `models.list` / `models.progress` / `models.done`, sha256
checked), so the app works offline afterwards. The only measurement we own is
the desktop one: 85 seconds of Egyptian speech in 109.3 seconds on a CI runner
CPU at 59.3% word error. A phone core has NEON and no AVX and throttles, so
five to ten minutes for the same 85 seconds is an estimate, not a measurement,
and nothing here has been timed on a phone.

The shape that follows: import, silence cut, colour and export on the phone's
own silicon (MediaCodec); captions to the machine over the JSON API that
already exists when it is reachable, and on-device transcription when it is
not, so the phone works alone and badly rather than not at all.

## The product's name, after stage 1 shipped another company's

Stage 1's first screen said "Concat". Two separate causes, and the fix for
each:

**The header was a literal.** `ProjectsScreen.kt:289` drew `Text("Concat")`
rather than reading the table. Seven literals in all carried the name -
that one, the About line and the clipboard label in `SettingsScreen.kt`, the
projects folder in `ConcatApplication.kt`, the export folder and fallback
name in `ExportManager.kt`, the fallback name in `EditorViewModel.kt`. All
seven are gone: the screen reads `app.name`, the rest are the product's name
as a plain string, and the phone's project folder and its `Movies/` export
folder are now "Elmohamdy Studio" so the folder a person opens matches the
app they made it with.

**The table had upstream's name in 650 values.** The merge added keys whose
values came from upstream verbatim, and the earlier zero-brand-loss check
could not see them: it compared values of keys that already existed, and
these were new keys. What was done, per key and not by find and replace:

- a new key, `app.name`, in all 26 locales, the same proper noun in every
  language (added to `SAME_KEYS` in `locales.py` so it is not counted as an
  untranslated English line);
- 25 keys whose value named the product: the name replaced, 650 values;
- six keys dropped outright - `account.asking`, `account.denied`,
  `account.failed`, `account.signInTitle`, `account.signOutTitle`,
  `start.onTheWeb`. They describe Concat Hub, an account and sync service we
  do not run, and no code in this tree reads them, so shipping them would
  have promised him a service that does not exist;
- `phoneEngineFailed.body` rewritten in English and Arabic to drop upstream's
  issue URL, and removed from the other 24 locales so Android falls back to
  English there rather than showing a sentence broken mid-clause. That is a
  gap a translator closes, and it is listed rather than hidden.

**The check that stops it coming back** is `scripts/check-product-name.py`,
run in the workflow after the words are generated. It fails on the upstream
name in any locale value and on any Kotlin string literal that starts with
it, and it fails when a locale has lost `app.name`. Exceptions live in
`scripts/product-name-allow.txt`, one key and a reason per line; nothing is
allowed today. It was tested against both failures on purpose - a value
injected into `en.json` and the literal put back in `ProjectsScreen.kt` - and
returned 1 for each before the revert returned it to 0.

**One thing to know about running `locales.py`:** it rewrites the locale
files to exactly the keys the code uses, so the first run in this tree drops
342 keys per locale that upstream's table carries and our code does not. That
is the tool's own behaviour, not damage, and the phone's 291 keys survive it
because the Kotlin references them.
