# Local Arabic transcript QA

Uses the local CPU whisper.cpp engine distributed by OpenWhispr, not the complete OpenWhispr desktop app. Native Studio Tools menu creates editable draft TXT/SRT. No cloud fallback, paid credits, account, telemetry or automatic installation in this adapter.

Reviewed runtime: OpenWhispr source45a8a4f1e9871b382e272b6d690c3781fc0c5d3c; CPU engine release0.0.11. Engine/model hashes are pinned in render.py. Set ELMOHAMDY_WHISPER_ENGINE and ELMOHAMDY_WHISPER_MODEL to the already-reviewed local files. Exact model is multilingual Whisper small-q5_1.1..60sec,50MB source limit,2CPU threads,180sec inference timeout. Sources, raw outputs, draft outputs and errors retained in a new folder. Original media is never edited.

OpenWhispr/whisper.cpp/Whisper are MIT licensed; preserve notices. Model conversion source https://huggingface.co/ggerganov/whisper.cpp . Upstream licensing source must be retained with distribution. No model or binary is bundled in the small source patch.

Egyptian Arabic qualification,23November2026: supplied reference video, base model30sec run9.89sec peak365MiB; small-q5_1 run25.83sec peak551MiB. Both execute, small better preserves sentence structure but misspells Arabic words and tool names. Full-reference GUI invocation produces draft files. These are unreviewed transcripts, not publishable captions and no accuracy percentage was measured. Native GUI visually inspected, build passed. Helper review required before broader use.

Engine can emit segment endpoints beyond source duration. Raw SRT/JSON is preserved. Draft generation bounds endpoints to measured decoded-audio duration and records a warning if changed. No audio stretching or trimming to hide a mismatch. No automatic timeline import.

Adapter2 adds explicit FFmpeg file/pipe protocol allowlist, preflight failure evidence, and copied engine/OpenAI notices. Positive5sec test passes and reports timestamp bounding warning honestly.61sec source rejected with retained failure, missing-model rejected without fallback.

Adapter3 closes helper-reported UTF8 read, parent-path resolution, post-run dependency rehash and preflight-evidence gaps. Validates decoded PCM stream, caps raw JSON2MB, skips empty cues, native Python -I. Actual60sec source and50MiB padded WAV pass;50MiB+1 and61sec reject. Native GUI rerun13:28 passes. Not hostile-input sandbox or portable installer.
