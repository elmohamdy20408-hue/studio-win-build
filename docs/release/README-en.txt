Elmohamdy Studio
Install and first use — Windows 64-bit


WHAT IT IS
A video editor that runs on your own machine. Nothing is uploaded, there is no account, and no internet is needed after installing: your footage stays on your computer from start to finish.


INSTALLING
1. Download Elmohamdy-studio-windows-x86_64-setup.exe (about 143 MB).
2. Double-click it. If Windows shows a blue "unrecognised app" screen, choose More info, then Run anyway. That appears because the file is not signed with a paid certificate, not because anything is wrong with it.
3. On the Choose Install Location page, keep the suggested folder or pick your own, for example D:\Elmohamdy. The install itself takes about 13 seconds.
4. When it finishes, Elmohamdy Studio is in the Start menu.

The editor needs no internet after installing, with one exception: the first time you use captions it downloads the speech model once, which takes as long as your connection takes. If you would rather not, captions stay off and everything else works.


FIRST RUN
The start screen opens: New project, Open project, and your recent projects underneath. There is nothing to set up first.


YOUR FIRST PROJECT
1. Drag a video file from Windows onto the start screen, or press New project.
2. The new-project sheet opens on the clip's own frame and frame rate: a 1080x1920 clip makes a vertical project, and a 60 fps clip stays 60 fps. You can change either by hand before pressing Create.
3. Choose where the project goes and press Create. The project opens with your clip in it.


AUTOMATIC EDIT
The button at the top right. Pick one video and the editor runs five steps in order, each one saying what it is doing above the timeline:

1. Import: reads the clip and puts it on the timeline.
2. Silence cut: finds the pauses in the sound and removes them. By default it removes a pause of half a second or longer, and keeps a little of the sound on each side of every cut so words are not clipped.
3. Colour: applies a ready-made colour look to the whole project.
4. Captions: writes down what is said. See below.
5. Export: writes film.mp4 into the project folder.

About the frame rate: the project takes the clip's own rate, so a 60 fps clip exports as 60 fps.


CAPTIONS, AND ARABIC IN PARTICULAR
Arabic captions still need review. The editor recognises an Arabic take, stops before writing anything, and asks whether you want Arabic captions. If you say no, it carries on: it cuts, grades and exports, with no captions. If you say yes, it writes them and marks the file as needing review.

Why it asks: on a test of natural Egyptian speech, the Arabic captions came out with about seven words wrong in every ten. On read Arabic, such as a news bulletin, that drops to about two in ten. Arabic captions are a draft to start from, not text ready to publish.

English captions are not affected by that warning.


EXPORTING
Export, top right. Choose where the file goes and the format, and it comes out at the project's own size and rate. The export runs entirely on your machine.

How long it takes: ten minutes of material took 28 minutes 52 seconds to export on the test machine, which draws on the processor because it has no graphics card. A machine with a card should be faster, but that is not measured. So plan for a long export on a long video.

Memory: a long file takes more. An hour-long 1080x1920 60 fps file peaked at 9.5 GB while exporting on the test machine, and a 40-minute one at 4.8 GB. So it is worth closing heavy programs while a long file exports.


UNINSTALLING
Windows Settings, Apps, Installed apps, Elmohamdy Studio, Uninstall. The editor is removed; your projects and footage stay where they are.


THE REAL NUMBERS
- The editor carries 244 tools: filters, transitions, effects and sound.
- 237 of them have been checked on a test machine, and all of those pass their check.
- 7 are not measured yet, because the test machine has no real graphics card; they need to be measured on a machine that has one.
- Arabic captions are not measured well enough, and the seven-in-ten figure above comes from one test on one recording.
- Export: a vertical 1080x1920 clip of 24 seconds, 22 seconds after the silence cut, took 19 seconds to export on the test machine, which draws on the processor because it has no graphics card. A machine with a card should be faster, but that is not measured.
- A long file: 60 minutes of vertical 60 fps, with 480 pauses, cut 479 of them (149 seconds), came out at 57.5 minutes, and the export took 68 minutes. A 30-minute file with 900 pauses was cut whole, came out at 24 minutes, in 37.6 minutes of work. Both exports were decoded end to end afterwards with no errors.

What has not been measured is written here so that you know it, not so that you worry: "not measured" means we have not tried it on this machine, not that it is broken.


IF SOMETHING GOES WRONG
Send one sentence: what you did, and what happened. Nothing technical is needed. If a message appeared, copy its words as they are.
