# Matte Contour on Elmohamdy Studio

Original discrete circular dilation of an existing alpha matte. It does not find people, remove backgrounds or segment opaque footage. Fully opaque footage stays unchanged.

Radius is 0-8 integer source pixels, nearest-integer rounded. Up to 197 neighbour samples at radius 8. Contour is clipped at the existing canvas edges; pad the source when more room is needed. Width changes on screen if the host scales the clip. No temporal smoothing or real-time hardware performance guarantee.

Uses scene-linear straight RGBA and the host display transfer. Only new alpha coverage is added, without double alpha at uniform feathered edges or contributions from invisible RGB.

Private-fork 0.2.9 reconstruction validation: effects 86 passed; render 113 passed, 1 upstream model benchmark ignored (no model fetched). All 424 package probes passed with GPU required, using software Vulkan. Independent CPU oracle checked 49,152 GPU pixels across 24 aspect/radius/opacity cases, with RGB tolerance 3/255. Opaque identity compared exactly. Own synthetic before/after cutout output was visually inspected. Not GUI, hardware-GPU or real-footage qualified.

Source diagnostic is diagnostic/main.rs, using concat-core, concat-effects and concat-render. It can be copied to concat-render/examples/elmohamdy_matte_contour.rs and run with cargo run -p concat-render --example elmohamdy_matte_contour. No third-party media or models.
