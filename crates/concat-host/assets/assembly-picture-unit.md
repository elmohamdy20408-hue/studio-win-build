# Assembly probe unit fixture

`assembly-picture-unit.mp4` is a generated blue frame held for one second.
It has no camera content, people, downloaded media or audio. It is used only
by ordinary host-boundary tests. It is never native GUI/export qualification,
creative or actual-content evidence.

- H.264, 64 x 48, 24 fps, 24 frames, video-stream duration 1.0 second.
- 2,107 bytes.
- SHA-256: c927b380d6d5eaf2d7d59bb5bf617c4a9a7dd8af633b6ec26edef3edfafe1e08
- Generated for this project, with no third-party footage. Retained under the
  repository's existing license; no separate rights or release claim.

Generation command (FFmpeg with libx264):

```sh
ffmpeg -hide_banner -loglevel error -f lavfi \
  -i color=c=blue:s=64x48:r=24:d=1 -an -c:v libx264 \
  -preset veryslow -crf 23 -pix_fmt yuv420p -map_metadata -1 \
  assembly-picture-unit.mp4
```

Tests embed the committed bytes and write them only into a fresh temporary
folder. Running the tests does not require the FFmpeg command-line program;
the existing host media-probe library reads the embedded fixture. Do not
regenerate or silently replace the fixture as part of a test run. Encoder
versions may produce different bytes, so an intentional fixture update must
record its new hash and probe values.

## Untimed elementary-stream variant

`assembly-picture-unit.h264` is a 1,070-byte Annex B stream copied from that
same synthetic MP4, with no re-encoding or new footage.
SHA-256: 6cde29968ad242f8f6a73b59611fc36f1c8ddd93b4a360f4e4ea0433560c49d1.
It has no container timing. The actual host probe sees picture with no
usable video-stream duration, and all three Session assembly paths refuse.
This tests an unknown picture bound, not a measured zero-duration video.
The raw demuxer's reported rate need not equal the MP4's container rate;
this fixture makes no independent playback-rate or timeline-length claim.

One-time stream-copy command, not run by the tests:

```sh
ffmpeg -hide_banner -loglevel error -i assembly-picture-unit.mp4 \
  -map 0:v:0 -c copy -bsf:v h264_mp4toannexb -f h264 \
  assembly-picture-unit.h264
```

The tests also create a minimal silent PCM WAV directly in memory and use
32 truncated MP4 bytes. They verify real-probe missing-video, unknown-picture
and unreadable cases, with no encoder command. Zero, negative and nonfinite
returned bounds remain covered by the injected-probe unit cases, not by an
assertion that a real zero/nonfinite-duration file was created.

The media path is `concat_host::media::probe` to `concat_media::probe`, which
uses `ffmpeg_the_third::format::input` and linked libraries, not a command-line
probe. The focused Session tests were also executed with an empty executable
search path. Shared FFmpeg libraries are still required at runtime.
