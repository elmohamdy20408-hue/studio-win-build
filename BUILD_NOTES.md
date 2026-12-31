# Elmohamdy studio — fork build notes (2026-11-08)
Fork: jub0t/Concat @ c6be3e05493759b9329de01bda27b4686bf1efa0 (AGPL-3.0-or-later).
Our modifications (all in git working tree vs upstream):
1. src/Cargo.toml: ort features "download-binaries","tls-native","copy-dylibs" -> "load-dynamic" (avoids openssl + avoids linking ONNX prebuilt that needs glibc 2.38; dylib loads at runtime as on Windows).
2. crates/concat-host/src/dirs.rs: IDENTIFIER "app.concat.editor" -> "studio.elmohamdy.app".
3. crates/concat/ui/app.slint: title "Concat" -> "Elmohamdy studio".
4. crates/concat/src/platform.rs: set_title("Concat") -> set_title("Elmohamdy studio").
5. crates/concat-vision/src/compact.rs + crates/concat-host/src/enhance.rs: model-dir ids -> "studio.elmohamdy.app".
Upstream LICENSE/LICENSING/TRADEMARK/THIRD_PARTY_NOTICES preserved untouched.
Linux sandbox build env (no sudo): rustup 1.93.1 minimal; FFmpeg 8.1 built from ffmpeg.org source (full internal, --disable-autodetect --disable-network --disable-x86asm --disable-programs) into /tmp/ffmpeg-dev; alsa/fontconfig/freetype/libclang/llvm14 from jammy debs extracted to /tmp/debs/root; env vars in /tmp/concat-env.sh.
Known sandbox limits: no H.264 encoder (LGPL, no x264; upstream CI uses OS/hardware encoders), no X display (GUI run needs Xvfb), GitHub Releases blocked (504).
Proven working: concat-cli JSON-RPC full chain (project.create/open, media.probe/import, edit.apply addClip, project.save, preview.frame real 1080p render).

## v02 (2026-11-08, successor agent) — visible brand identity
1. locales/en.json + locales/ar.json: 32 product-name string values "Concat" -> "Elmohamdy studio" (values only; keys, URLs, upstream links untouched).
2. locales/*/settings.lime display value -> "Scarlet"/"قرمزي"; theme accent-names[0] "Lime" -> "Scarlet".
3. theme/dark.slint accent[0] lime -> scarlet #ff4438 (hover #ff6a60, soft 33 alpha, on #ffffff); light.slint -> #d92d20 (hover #b82418). Default accent is now brand red.
4. theme playhead: dark #cbf53f -> brand yellow #ffd21f; light #4d7c0f -> #e6b800.
5. ui/start.slint VersionLine footer "Concat " -> "Elmohamdy studio ".
License/attribution files untouched (LICENSE, THIRD_PARTY_NOTICES.md, TRADEMARK.md, LICENSING.md).
Render-harness changes (slint-viewer preview only, NOT in this tree): i18n callback defaults fed from locales json, seats default layout, frames-timecode rate guard. Preview screenshots: shot-start-en/workspace-en/start-ar/workspace-ar (2026-11-08).

## Internal Windows delivery QA (2026-12-12)

- Known issue: the `concat.exe --mcp window` stdio client on the clean Windows runner closed its pipe before completing the handshake (run 48989079551). The editor's normal launch was verified separately. Do not infer an editor launch or export failure from the stdio result. Follow up after the December 19 delivery.
- Delivery gate: install the current `setup.exe` on a clean Windows machine, open the installed editor, import a synthetic clip with tone, and export through the GUI. Verify H.264 video and audible/non-silent audio with the resulting MP4. A staged binary or a command-line render is not a substitute for that test.

## Scene rendering: no renderer inside the app (decided 2026-12-31)

- Decision: scenes render outside the app and arrive as clips. No webview, no capture loop, no frame contract in the engine. Nothing in the app is extended to render scenes.
- Why: the HyperFrames entry (`on_hyperframes_render` in `crates/concat/src/lib.rs`) is one callback that shells out to `python -I tools/hyperframes/render.py <project> <output>`, which runs a pinned Node runtime and hands back a finished MP4. There is no Chromium surface in the app - no webview, wry or tauri dependency anywhere - so there is nothing to drive frame by frame, and that script is bounded for QA (one composition, 1920x1080 max, 0.1-10 s, fps 24/25/30, 45 s timeout, runtime path defaults to a Linux QA folder).
- What that means in use: a motion graphic that arrives as a file is footage. It can be cut, trimmed, layered and undone like any other clip, and the app already imports video.
- Revisit only with evidence from real use, not with a hunch. If scene-as-clip turns out to be clumsy, bring the use case that broke, not the architecture preference.
