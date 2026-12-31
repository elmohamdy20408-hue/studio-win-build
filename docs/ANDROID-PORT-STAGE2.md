# Stage 2: what the phone app asks of our engine, method by method

Measured 31 Dec 2026 by reading upstream's `concat-mobile` (7 files, 3,348
lines) and its Kotlin against our 0.2.9 tree. This is a list, not an estimate.

## The bridge itself is close

Upstream's `concat-mobile` names 21 engine paths. 18 exist in our tree under
the same names:

    concat_api::Api, ApiError, EventSink          concat_host::AppDirs, Session
    concat_export::ColorSpace, ExportClip,        concat_host::crash, logs, machine,
      PreviewSources                                media, playback, preview,
    concat_media::set_hardware_decode               projects, session
    concat_speech::tts                            concat_host::awake

Three do not exist here at all, under any name I could find:

    concat_api::wire      the wire `Command` the Kotlin builds for edit.apply
    concat_host::awake    the keep-awake hook the export service uses
    concat_render::memory a memory report

So the crate compiles against our engine with three small modules added, not a
rewrite. That is the good news, and it is why stage 2 is not the 296-file
rebuild the file drift first suggested.

## The distance is in the API surface, not the bridge

The Kotlin app sends 38 `concat-api` methods. Our engine names 18 of them:

    project.list/create/open/get/save/close, project.setVideo, template.list/
      instantiate/save, catalogue.list, media.import, edit.apply/undo/redo,
      export.run/cancel, preview.frame

20 it does not name at all, and every one of them is a feature the phone UI
draws:

    captions.transcribe, captions.styles, captions.import, captions.place,
      captions.cancel          the captions sheet: on-device transcription,
                               caption styles, importing and placing lines
    media.filmstrip, media.peaks
                               the timeline's thumbnails and waveform
    models.list/download/delete
                               downloading the speech and vision models
    clips.bounds, clips.freeze, clips.replace, clips.reverse,
      clips.useReversed, reverse.cancel
                               the clip panel's edit operations
    shapes.list              the shapes/stickers sheet
    speech.speak, speech.cancel
                               reading text aloud with the phone's voice
    project.cover            the cover frame the projects screen shows

That is the honest measure of "how far is the phone from the desktop": 20 API
methods and 3 modules, on top of the 437-key language table (197 of them the
phone itself asks for) already merged.

## What to do about each of the 20

Each is a decision, not a task to grind: port it from upstream, or drop it from
the phone UI for the first build. The first build wants import, silence cut,
colour, captions and export, so the minimum set is:

    media.filmstrip, media.peaks   the timeline cannot draw without them
    captions.transcribe, captions.import, captions.place
                                   captions are one of the five steps
    models.list/download           nothing transcribes until a model is there
    export.run (have) and its progress events (have)

Deferable for a first build: clips.freeze/reverse/replace/useReversed,
reverse.cancel, captions.styles, captions.cancel, shapes.list,
speech.speak/cancel, project.cover, models.delete. Their UI can be hidden or
disabled with a reason, the way the Windows build disables a tool that needs a
clip.

## What is still unproven

None of this has been compiled: this environment has 2GB of memory against a
link upstream measures at a 16GB runner plus 12GB swap. The three missing
modules and the 20 methods are read from source, not from a build.
