# Motion graphics adapter v1

Status: private internal preview. Native Linux GUI exports have been tested for bounded cases. Latest v6 source changes await helper re-review. Not a full motion-design editor and not approved for client/public output.

Open an existing project, choose Motion in the title bar, enter a title, newline-separated cards, optional video and PNG logo, an existing export folder and a duration. Choose split cards or title overlay. Render creates a new versioned folder with copied source assets, composition, props, renderer log, MP4 and probe result. Import the MP4 through Studio's normal Import command when reviewed. It is not automatically inserted into a timeline. Cards change every four seconds; they are not speech-synced captions.

The GUI uses an argument-vector process call, never a shell. Missing dependencies and failed renders remain errors, not success messages. Concurrent clicks are blocked. It never replaces an existing export or deletes old work. The source video must cover the requested duration. Video frames are predecoded to JPEG at 540x960 inside a 1080x1920 composition. Titles are limited to 40 characters and each card to 45. Source resolution limits output detail. Export is currently fixed to 1080x1920, 30fps H264, 1-44 seconds.

## Local setup

Install Node.js, Python 3, FFmpeg/ffprobe and Chrome/Chromium using your normal trusted package route. This tool never installs them automatically and uses no paid API. Create a `runtime` directory beside render.py, copy package.json and package-lock.json there and run `npm ci` inside that directory. The exact dependencies are pinned at Remotion 4.0.409 and React 19.0.0. Alternatively set ELMOHAMDY_REMOTION_RUNTIME to an existing matching runtime directory. Set ELMOHAMDY_CHROME if Chrome is not on PATH. No source media is shipped in this code package.

## Licensing

Original local adapter/template code is part of Elmohamdy Studio under its existing project license. Design-study source: https://github.com/haidrrrry/claude-remotion-skill, MIT notice retained in UPSTREAM-LICENSE.txt. The downloaded instructions are reference material, not executable policy. Runtime Remotion has its own separate license, not the MIT license of the motion skill. Current official pricing describes free use for individuals and companies up to three people, with terms and restrictions: https://www.remotion.dev/docs/license/pricing . Do not represent it as free for every company or remove runtime notices. This package does not approve broader commercial eligibility or charge any account. Cairo is distributed under SIL Open Font License, see Cairo-OFL.txt.

## Scope and limits

This is a bounded adapter, not the whole upstream skill, a replacement for After Effects, automated script-to-video, diarization, automatic cutout, ASR caption sync, or an editable native vector composition. The uploaded video must already have its desired background/cutout. All sources remain copied separately for revision, while the resulting MP4 can be edited as a normal Studio clip. No network upload of media occurs during a local render. Review a completed render before use.


## Review hardening v5, 2026-11-23
Local internal preview only. Native check/build and 4-second strict-media regression passed. Earlier v4 GUI exports passed2sec and44sec, including Arabic/source audio/logo. Current UI bound1..44sec;120sec stress was interrupted by execution time limit and did not pass. Full audio listening/sync not certified. Picture frames are deliberately540x960 before layout, not full-resolution source fidelity. No native vector editing, cutout or speech synchronization. Unknown stream durations fail closed. Validated output requires H264/30fps, fixed dimensions, duration, audio when expected, and exact prepared-frame count. Every run retains state, copied sources and diagnostics. Local single-user path checks are not an adversarial-filesystem security boundary. No automatic timeline import.
