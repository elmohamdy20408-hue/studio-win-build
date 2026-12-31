# One step onto the branch

    git checkout -b android/upstream-phone-app
    tar xzf android-branch.tar.gz -C <repository root>
    git add -A && git commit

That puts in place:

    android-native/                      upstream's Compose app, 64 files, label "Elmohamdy Studio"
    src/crates/concat/locales/           26 files, +437 keys each, nothing existing changed
    scripts/locales.py                   upstream's: it also scans the Kotlin for R.string keys
    scripts/locale-merge.py              the merge, rerunnable, additive by construction
    .github/workflows/mobile.yml         new file, workflow_dispatch only
    docs/ANDROID-PORT.md                 the two trees, the drift, the FFmpeg asset, the caption shape
    docs/ANDROID-PORT-STAGE2.md          the 38 methods against the 18 we serve

Then dispatch mobile.yml. Stage 1 needs no Rust, no NDK compile and no 16GB:
the Compose app builds on the in-memory engine and the job starts it on an
emulator. It ships nothing and it is not the app.

What is already proved about the words: 26 files, 0 modified values, 0 removed
keys, 11,362 added; scripts/locales.py green, every locale 1,027 lines, 0
missing, 0 stale.
