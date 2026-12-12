# Stabilization and selective-color helper review
20 November 2026, 15:29 Africa/Cairo. Research and algebra checks only, not native app qualification.

## Coverage and result
The identical generic question was submitted to Claude, ChatGPT, Grok, DeepSeek and Muse. All five returned answers. No private files, project code, footage, new payments or connectors were supplied. Claude and ChatGPT showed Free; the other existing sessions were used without upgrades. Muse used its existing account. Gemini on the approved profile returned no-access; another available session belonged to an unapproved different account and was not used to submit the question. No claim of six successful consultations.

Best first implementation: a two-pass per-shot rigid/similarity stabilizer with confidence-gated motion, an explicitly composed camera path, Gaussian-smoothed path and geometrically checked fixed crop; and a separate inspectable soft hue/saturation matte constrained by an editable spatial mask. Lab is an optional alternative key, not a universally cleaner object selector.

## Contributions accepted, with qualifications
- Claude: useful per-shot reset, downscaled estimation, single-resampling warp and qualifier-plus-spatial-mask plan. Reject its exact additive trajectory as a general rotation solution, low-confidence zero substitution, universal Lab superiority, straight-line-in-Lab edge claim and unwarped temporal mask blur.
- ChatGPT: strongest practical separation of matte from grade, explicit measurement-invalid state, tracked spatial constraint and warning against naive temporal mask averaging. Its printed reversed-edge smoothstep is replaced below by a standard positive-width definition.
- Grok: useful crop-budget discussion and Gaussian baseline. Its inverse/order formula is convention-dependent, so do not copy it without the declared mapping below. Rough crop percentages are not a geometric guarantee.
- DeepSeek: useful circular hue-distance test and deinterlacing/frame-sequence warning. Reject its unqualified cleanest-HSL claim and suggestion that simply increasing smoothing universally preserves pans.
- Muse: useful hue circular mean, separate scale-drift control and scene-cut reset. Reject its unsupported universal HSL ranking, fixed FFT failure thresholds, automatic periodic re-anchoring and zero-end-correction requirement. Its supposed Lab straight-line edge model is not generally valid; Lab conversion is nonlinear. Its claim that a Lab gate necessarily excludes same-hue background objects is false when colors overlap. Numeric sigma/crop/key examples are starting guesses, not validated settings.

## 1. Stabilization contract
Declare the convention in the implementation and tests. With column-vector image points, let M_t map frame t-1 coordinates to frame t. Define T_0=I and T_t=M_t*T_(t-1), mapping reference coordinates to the observed current frame. Let S_t map reference coordinates to the desired stabilized output. Then the forward source-to-output correction is W_t=S_t*inverse(T_t). A destination-to-source resampling loop uses inverse(W_t). This avoids copying the helpers' mutually inconsistent signs/order.

Compose transforms, then extract translation, unwrapped angle and optional log-scale for a simple smoothed path. Do not add raw translation deltas through changing rotations as though axes never move. Small-angle component sums are an approximation, not the general SE(2) operation. Do not directly average rotation matrix elements if the desired output must remain exactly rigid.

Offline baseline:
1. Decode and preserve frame identity/timestamps. Analyze at a smaller resolution, with translations scaled back correctly.
2. Estimate rigid or similarity motion. Ordinary phase correlation directly estimates translation, not rotation. Feature tracking plus robust fit is the next practical option. No arbitrary universal FFT angle/shift thresholds.
3. Validate confidence/inlier distribution/residuals and reject outliers before path composition. Missing measurements stay invalid; do not silently label them true zero motion. Short-gap interpolation or bounded fallback is a policy with visible confidence, not proof of zero camera movement.
4. Split at scene cuts. Never smooth or accumulate across them.
5. Smooth camera-path parameters with a centered normalized Gaussian. Express strength in seconds and derive frame radius, or handle timestamps explicitly for VFR. At endpoints, truncate and renormalize or use a documented padding rule. Test pan starts/ends; centered filtering is zero-phase in the interior, not free of endpoint/acceleration artifacts.
6. Build correction W and crop/zoom as one composed transform, then resample the original once. Cache analysis separately from smoothing controls.

Gaussian smoothing is a proven baseline, not a perfect intentional-motion classifier. Current vid.stab also documents L1-optimal piecewise static/linear/parabolic paths with a built-in solver. Do not claim it only has Gaussian or that an external solver is always required. L1 is optional complexity for later, not necessary for v1.

### Crop and border safety
Do not use a percentage heuristic as proof that no black pixels are exposed. For each frame, inverse-map the four corners of the desired output rectangle through the total correction/zoom, allowing the resampling support margin, and verify they lie inside the valid source rectangle. Affine transforms map the rectangle to a convex quadrilateral, so this is a usable containment check. Solve a centered fixed zoom/crop over all valid frames of the shot; if the required crop exceeds the allowed budget, warn or reduce stabilization and recompute. An adaptive zoom needs smooth conservative bounds, not per-frame zoom jumps.

Replicate/mirror/previous-frame fills synthesize border content and can streak or ghost. They are explicit alternatives, not recovered real pixels. Rolling shutter, parallax, moving foreground, low texture, blur and extreme zoom remain failure modes for a single global transform. Do not arbitrarily re-anchor every few seconds, which can create jumps. Two passes must consume the same frame sequence, including matching rate/trim/deinterlace decisions.

## 2. Selective-color contract
No HSL/HSV/Lab slice can semantically identify a single car when another object has the same color, or recover all white reflections and shadows as paint. Start with an artist-readable H/S plus optional lightness/value qualifier, but combine it with a polygon/brush/trackable spatial constraint. Keep the matte separately inspectable, editable, cacheable and reusable for several grade operations.

A minimal soft key in degrees:
- Normalize h and h0 to [0,360).
- dh=abs(((h-h0+180) mod 360)-180), using a non-negative modulo operation.
- hueWeight=1-smoothstep(innerWidth,outerWidth,dh), where 0<=innerWidth<outerWidth<=180.
- satWeight is the product of a rising soft low threshold and falling soft high threshold. Add a separate broad L/V window only when needed.
- matte=clamp(hueWeight*satWeight*optionalLightnessWeight*spatialMask,0,1).
- Define zero-feather/equal-threshold behavior explicitly; never divide by zero or rely on reversed-edge smoothstep.

Hue is unreliable around achromatic pixels in every polar color representation, including Lab/LCh at low chroma. Fade by chroma/saturation rather than trusting the angle there. If sampling/averaging hue, use circular mean and a chroma/saturation weighting rather than averaging 359 and 1 as 180.

Lab alternative: convert from a declared input/working color space with the correct transfer function and white point; choose soft a*b* distance/ellipse, or a hue/chroma wedge in LCh. Ignoring L* does not make the key illumination-invariant. A single tight a*b* disk can miss dark paint whose chroma contracts toward neutral. Multiple paint samples or a broader wedge plus spatial mask may be more useful than multiplying many narrow keys. Test against the actual car clip before choosing the default. Do not claim a particular proprietary grader internally uses a hybrid without evidence.

### Edges, reflections and motion
Color-key softness is not recovered geometric alpha. Anti-aliased pixels already mix foreground and background, so a soft key helps but cannot guarantee no fringe for large recolors. Do not assume those mixtures make straight lines in Lab. Avoid binary threshold then broad blur. Use small optional edge-aware refinement, inspect at full resolution, keep fractional mask values, and preserve the original for the final mix. Composite grade strength consistently in the working space; linear-light final blending is a sensible reference test, not a reason to feed an arbitrary linear RGB buffer into an sRGB-defined HSV conversion.

Strong speculars can remain unchanged for paint hue changes. Whole-object exposure/contrast changes require a different spatial/object coverage policy. Dark paint, black trim, windows and same-colored background cannot all be solved by widening the hue range. Do not fill reflection holes blindly if those areas should remain different.

For video, smooth key parameters or motion-compensate a prior matte before blending it with current evidence. Unwarped temporal averaging leaves trails on moving cars. Reset on cuts/tracking failure and include occlusion cases.

## Algebra checks actually run
Original local numerical checks, not helper-generated code: W*T*p equals S*p with zero residual for a mixed rotation/translation test. A 10-pixel x translation followed by a 90-degree rotation composes to a 10-pixel y translation, while naive summed dx/dy stays x. Circular hue distance 359↔1 is 2 degrees, equal hues give 0, opposite hues 180. Positive-width smoothstep key gives 1 at its center and 0 at its outer bound. These tests do not prove estimator quality, crop behavior, real footage or app export.

## Required app-level tests
- Synthetic known translation plus rotation, static jitter, constant pan and accelerating pan endpoints.
- Cut, missing measurements, moving foreground, low texture, duplicated/VFR frames and budget-exceeding crop.
- Red across 359/0/1, zero saturation, feather=0, mixed Arabic UI is unrelated to numeric color storage.
- Car paint in sun/shade, strong reflections, same-hue background, hairline/antialiased edges, moving mask and occlusion.
- UI invocation, matte preview, save/reopen, undo/redo, invalid input, complete export/decode and actual pixel inspection. Zero new qualified tools from this research.

## Primary evidence
- https://github.com/georgmartius/vid.stab/ : current LPF/L1 features, two-pass frame alignment, deinterlacing and crop options.
- https://ffmpeg.org/ffmpeg-filters.html#vidstabtransform : smoothing and static/adaptive zoom semantics.
- https://docs.opencv.org/5.0/extra_modules/videostab_motion.html : supported models, robust estimation and crop inclusion helpers.
- https://docs.opencv.org/5.0/extra_modules/classcv_1_1videostab_1_1GaussianMotionFilter.html : Gaussian filter API.
- https://github.com/opencv/opencv_contrib/blob/4.x/modules/videostab/src/motion_stabilizing.cpp : actual Gaussian local-motion averaging and normalization; not identical to every helper's parameter-sum sketch.
- https://docs.darktable.org/usermanual/development/en/darkroom/masking-and-blending/masks/parametric/ : multiple color-space channels and soft range controls, not one universal best key space.
- https://docs.opencv.org/4.x/da/d97/tutorial_threshold_inRange.html : HSV range selection and representation caveats.
- https://www.w3.org/TR/css-color-4/ : defined color-space conversions and powerless hue near achromatic axes. Current retrieved draft dated18November2026.

## Helper conversations, not authorities
- Claude: https://claude.ai/chat/072db2ce-1938-40b2-b762-1d4ebc1e906a
- ChatGPT: https://chatgpt.com/c/6b004a82-9a64-83ea-8e39-0e8eaf29abf5
- Grok: https://grok.com/c/54b2f984-79da-4252-bd35-9ae39f0d197f?rid=f0d52d70-0c13-4eb9-880b-6a5f79659552
- DeepSeek: https://chat.deepseek.com/a/chat/s/27c98d6c-d6f6-4d8d-a63d-47f50eb0a37e
- Muse: https://muse.ai/thread/c97ee448-6a73-46ad-bb92-8c970573ebc9
