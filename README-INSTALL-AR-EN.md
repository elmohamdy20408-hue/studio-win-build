# Elmohamdy studio 0.2.9 — Windows (test build) / نسخة ويندوز للتجربة

نسخة تجريبية غير موقّعة، مبنية من فرع `win-ci` (الكوميت `615878d`).\
Unsigned test build from branch `win-ci` (commit `615878d`).

---

## العربية

### التسطيب
1. نزّل `Elmohamdy-studio-0.2.9-windows-x86_64-setup.exe`.
2. شغّله. ويندوز هيطلع تحذير أزرق: **"Windows protected your PC"** — اضغط **More info** ثم **Run anyway**.
   (النسخة مش موقّعة بشهادة، فالتقدير بيظهر مرة واحدة بس.)
3. اختار مكان التسطيب وكمّل. البرنامج بيتسطّب ويظهر في قائمة ابدأ باسم **Elmohamdy studio**.
4. في بديل: `Elmohamdy-studio-0.2.9-windows-x86_64.msi` لو محتاج تسطيب صامت لأجهزة كتير.

### أول تشغيل
- هتفتح شاشة "Welcome back" فيها **New project** و **Open project** و **Recent projects**.
- **New project** → اختار مقاس الفريم والسرعة → البرنامج يفتح شاشة المونتاج.
- **Import** (في تاب Media) → اختار فيديو من جهازك → اسحبه على التايم لاين.
- **Export** (الزرار الأحمر فوق يمين) → MP4.

### اللي شغال في 0.2.9
- فتح البرنامج، إنشاء مشروع، استيراد فيديو، تايم لاين متعدد المسارات، معاينة، حفظ وفتح مشروع، تصدير MP4 بصوت.
- 128 أداة مدمجة (فلاتر، مؤثرات، انتقالات، أدوات صوت) اتطبقت على كليب حقيقي واتأكدت في حالة المشروع، صفر فشل.
- 66 حزمة إضافية عدّت الفحص الكامل (تحميل + عينات + اختبارات)، بس **لسه مش مدمجة في البناء ده** — بتحمّل من مجلد المستخدم وقت التشغيل.
- واجهة عربية، وخطوط عربية.

### اللي لسه مش شغال أو محتاج معرفة
- **النسخة مش موقّعة**: SmartScreen هيحذّر أول مرة (الحل فوق).
- **كروت الأدوات** مش بتترسم على جهاز من غير كارت شاشة (المعاينة بتشتغل على الـGPU؛ لو الجهاز GPU ضعيف ممكن المعاينة تطلع سودا — لو حصل كده قوللي).
- **الحزم الـ66** مش ظاهرة جوه البرنامج في النسخة دي.
- **فتح مشاريع Premiere / After Effects / CapCut** لسه مش موجود.
- الأدوات اللي محتاجة موديلات (تفريغ صوت، إزالة خلفية) بتحمّل الموديلات أول مرة.

---

## English

### Install
1. Download `Elmohamdy-studio-0.2.9-windows-x86_64-setup.exe`.
2. Run it. Windows shows **"Windows protected your PC"** — click **More info**, then **Run anyway**.
   (The build is unsigned, so that warning appears once.)
3. Pick a folder and finish. It installs and appears in the Start menu as **Elmohamdy studio**.
4. Alternative: `Elmohamdy-studio-0.2.9-windows-x86_64.msi` for a silent install across machines.

### First run
- A "Welcome back" screen with **New project**, **Open project** and **Recent projects**.
- **New project** → pick frame size and rate → the editor opens.
- **Import** (Media tab) → choose a video → drag it onto the timeline.
- **Export** (red button, top right) → MP4.

### What works in 0.2.9
- The window opens; new project; import video; multi-track timeline; preview; save and reopen a project; export MP4 with sound.
- 128 built-in tools (filters, effects, transitions, audio) applied to a real clip and verified in the project state, zero failures.
- 66 extra packages pass the full package check (load, fixtures, probes) but are **not baked into this build**; they load from the user's folder at run time.
- Arabic UI and Arabic fonts.

### What does not work yet, or is worth knowing
- **Unsigned build**: SmartScreen warns the first time (see above).
- **Effect cards** are not drawn on a machine with no graphics card (preview needs the GPU; on a weak GPU the preview pane can be black — tell us if you see that).
- The **66 extra packages** are not visible inside the program in this build.
- Opening **Premiere / After Effects / CapCut** projects is not there yet.
- Tools that need models (transcription, background removal) download them on first use.
