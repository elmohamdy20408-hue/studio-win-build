# The phone app: what exists, what is ported, what is proven

Written 31 Dec 2026 while establishing the Android build. Everything below
was read or run at source; nothing here is remembered.

## The two trees

| | this repository (0.2.9, Rust 1.93.1) | upstream `jub0t/concat` (0.2.15, Rust 1.95) |
|---|---|---|
| phone app | `src/crates/concat-android`, a Slint window packed by cargo-apk; shell in `src/crates/concat/ui/phone/` (editor.slint 1,726 lines + canvas/sheet/controls) | `android-native/`, 64 files of Kotlin + Jetpack Compose |
| engine bridge | `src/crates/concat-mobile`, 1,331 lines, 18 methods (import, play, seek, surface, stats) | `src/crates/concat-mobile`, 3,348 lines: the same 18 methods plus a JSON `EditorApi.call`, `Preview`, `ApiEvents`, phone voice, keep-awake |
| CI | no mobile workflow among the 57 | `.github/workflows/mobile.yml`, 90-minute job, emulator smoke on API 30 and 35 |

Upstream replaced the Slint phone shell with the Compose app. Our fork is on
the path it left behind, six minor versions back. That is why the port below
adopts the Compose app rather than repairing the Slint one.

## How far apart the two trees are

Measured by comparing blob hashes file by file (`git ls-tree -r`):

- 824 engine files in common: 528 identical, 296 different.
- 634 files exist only upstream; 147 only here (his customisations).
- Phone stack: concat-host 30 of 35 files differ, concat-media 15 of 30,
  concat-api 5 of 6, concat-mobile 4 of 4, concat-export 5 of 5, concat-core 7 of 10.

The words: the Compose app asks for 291 `R.string` keys. 197 of them are
absent from our English table, and absent from Arabic too - they are features
we do not have (caption styles karaoke/pop/highlight, one-word and two-line
splitting, and the rest). Upstream's table carries 437 keys our 26 locale
files do not have at all.

## What the phone build actually costs

From upstream's own `mobile.yml`, which is the only place this has been done:

- the link is the wall: "linking the engine in one codegen unit comes close to
  the runner's memory at its peak ... the runner itself was killed mid-build",
  so the job adds a 12GB swap file to a 16GB ubuntu-24.04 runner;
- 90-minute timeout; FFmpeg for the ABI built from source and cached; NDK and
  SDK from the runner image; Gradle's downloads cached;
- the APK that ships is arm64; x86_64 is built only for the emulators, because
  under ARM translation ONNX Runtime's CPU detection crashes as the library
  loads, before any of the app's code;
- no phone build passes unless it starts on an emulator (KVM required).

## What is proven here, and what is not

Proven, in this environment: the inventory above; the drift numbers; and the
FFmpeg asset in Google Drive (`ffmpeg-android-aarch64.tar.gz`, 9 Nov, 13MB):
extracted and checked - LIBAVCODEC 62 (FFmpeg 8.x), target-os=android,
arch aarch64 cpu armv8-a, `--enable-jni --enable-mediacodec`, static archives
for avcodec/avformat/avutil/avfilter/avdevice/swscale/swresample, built with
`-Wl,-z,max-page-size=16384`. It is the piece that cost hours last time and it
is intact.

Not proven, and not claimable: no APK exists. This environment has 2GB of RAM,
one core, no swap, no KVM and no git credentials, against a link measured at a
16GB runner plus 12GB swap. No emulator can run here either.

## Stage 1 (this branch): the shell, which builds without the engine

`android-native/` is added as it is upstream, with two changes: the launcher
label is "Elmohamdy Studio", and nothing else - the package stays
`app.concat.editor` so it installs over the Slint app as an update, and the
project folder stays `Concat` so projects carry over.

This app builds with Gradle alone (`assembleDebug`) on the in-memory
`FakeEngineBridge`, which is upstream's own arrangement: the native bridge is
compiled in only when `app/src/main/java/uniffi` exists, which `build-rust.sh`
generates. So stage 1 needs no Rust, no NDK compile and no 16GB, and it proves
the UI, the generated strings, the signing, the install and the launch.

One step stands between this branch and a green build: the 197 keys. Until
they are in the language table, `scripts/locales.py` stops and the Kotlin has
no `R.string` to resolve. The mechanical fix is to add upstream's values for
the missing keys to our 26 locale files (437 each, 11,362 entries), keeping
every value we already have - a scripted merge, reviewable as data only.

## Stage 2: the engine

Port `src/crates/concat-mobile` (7 files) and reconcile the 296 differing
engine files from 0.2.9 to 0.2.15. This is a rebase of the engine, which the
Windows lane needs eventually anyway, and it must not merge until the phone
build is proven and the Windows build has been re-verified on the rebased tree.

## Captions on a phone

Upstream transcribes on the device: whisper models download on first use
(`ModelStore`, `models.list` / `models.progress` / `models.done`, sha256
checked), so the app works offline afterwards. The only measurement we own is
the desktop one: 85 seconds of Egyptian speech in 109.3 seconds on a CI runner
CPU at 59.3% word error. A phone core has NEON and no AVX and throttles, so
expect several times that - five to ten minutes for the same 85 seconds is an
estimate, not a measurement, and nothing in this build has been timed on a
phone.

The shape that follows: import, silence cut, colour and export run on the
phone's own silicon (MediaCodec); captions go to the machine over the JSON API
that already exists when the machine is reachable, and fall back to on-device
transcription when it is not, so the phone still works alone and badly rather
than not at all.
