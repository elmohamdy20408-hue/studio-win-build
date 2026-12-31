# Stage 2: what the phone app asks of this engine, method by method

Measured 31 Dec 2026 against `origin/windows-cpu-threads`, by reading
upstream's `concat-mobile` (7 files, 3,348 lines) and its Kotlin against this
branch. This is a list, not an estimate.

## The bridge is close

Upstream's `concat-mobile` names 21 engine paths. 18 exist on this branch under
the same names: `concat_api::Api`, `ApiError`, `EventSink`; `concat_host::`
`AppDirs`, `Session`, `crash`, `logs`, `machine`, `media`, `playback`,
`preview`, `projects`, `session`; `concat_export::ColorSpace`, `ExportClip`,
`PreviewSources`; `concat_media::set_hardware_decode`; `concat_speech::tts`.

Three do not exist here under any name:

    concat_api::wire       the wire `Command` the Kotlin builds for edit.apply
    concat_host::awake     the keep-awake the export service uses
    concat_render::memory  a memory report

## The distance is the API surface

The Kotlin app sends 38 `concat-api` methods. This branch names 18 of them:

    project.list/create/open/get/save/close, project.setVideo,
    template.list/instantiate/save, catalogue.list, media.import,
    edit.apply/undo/redo, export.run/cancel, preview.frame

20 it does not name, and each one is a feature the phone UI draws:

    captions.transcribe, captions.styles, captions.import, captions.place,
      captions.cancel                     the captions sheet
    media.filmstrip, media.peaks          the timeline's thumbnails and waveform
    models.list, models.download, models.delete
                                          the speech and vision models
    clips.bounds, clips.freeze, clips.replace, clips.reverse,
      clips.useReversed, reverse.cancel   the clip panel's edit operations
    shapes.list                           the shapes sheet
    speech.speak, speech.cancel           reading text aloud
    project.cover                         the projects screen's cover frame

## What to port for a first build, and what to hide

Port six: `media.filmstrip`, `media.peaks`, `captions.transcribe`,
`captions.import`, `captions.place`, `models.list`, `models.download`. Without
the first two the timeline cannot draw; without the rest the captions step does
not exist.

Defer twelve and disable their controls with a reason, the way the Windows
build disables a tool that needs a clip: `clips.freeze`, `clips.reverse`,
`clips.replace`, `clips.useReversed`, `reverse.cancel`, `captions.styles`,
`captions.cancel`, `shapes.list`, `speech.speak`, `speech.cancel`,
`project.cover`, `models.delete`.

## Not compiled

None of this has been built: 2GB here against a link upstream measures at 16GB
plus 12GB swap. The three modules and the twenty methods are read from source.
