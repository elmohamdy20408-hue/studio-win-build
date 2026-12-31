# One step onto the branch

    git checkout -b android/upstream-phone-app
    tar xzf android-branch.tar.gz -C <repository root>
    git add -A && git commit

Rooted at the repository as `origin/windows-cpu-threads` has it: no `src/`
anywhere, `crates/` at the root.

    android-native/                 upstream's Compose app, 64 files, label "Elmohamdy Studio",
                                    version from ../Cargo.toml, words from ../crates/concat/locales
    crates/concat/locales/          the branch's 26 files plus 527 keys each, nothing existing changed
    scripts/locales.py              new here: the inventory, adapted to this layout, and it also
                                    scans the Kotlin for R.string keys
    scripts/locale-merge.py         the merge, rerunnable, additive by construction
    .github/workflows/mobile.yml    new file, workflow_dispatch only
    docs/ANDROID-PORT.md            layout, the two trees, the numbers, the FFmpeg asset, captions
    docs/ANDROID-PORT-STAGE2.md     the 38 methods against the 18 this branch serves

Proved against `origin/windows-cpu-threads` before packaging, by unpacking this
archive over a clean copy of that branch and running the checks there:
26 locale files, 0 modified values, 0 removed keys, 13,702 added; en.json 1,216
to 1,743; `python3 scripts/locales.py` exits 0 with 0 missing English, where
the unmerged branch exits 1 with 207.

Then dispatch mobile.yml. Stage 1 needs no Rust, no NDK compile and no 16GB.
