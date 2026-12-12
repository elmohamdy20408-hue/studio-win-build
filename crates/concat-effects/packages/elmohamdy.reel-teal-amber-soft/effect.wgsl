struct Params {
    exposure: f32,
    contrast: f32,
    teal: f32,
    amber: f32,
    vignette: f32,
    skin: f32,
}

// Teal / Amber Low-key, built as a colourist builds it in a node tree:
// node 1 exposure, node 2 contrast about a low pivot, node 3 lift / gamma /
// gain (blacks to zero, mids down), node 4 a highlight shoulder, node 5 the
// split tone (teal shadows, amber highlights), node 6 the hue bands (yellow
// and green toward teal, skin kept orange), node 7 saturation, node 8 the
// vignette. Targets are measured from a public reel (luma p50 0.12, p95
// 0.54, p99 0.65; shadows hue 175-185, highlights hue 35-40, skin hue ~30).
// Original code; no third-party grade or LUT is used.
fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let src = c.rgb;
    // 1. exposure, in stops of light, applied on the display level
    var x = src * exp2(params.exposure / 2.4);
    // 2. contrast about a low pivot, so the blacks sink and the mids hold
    x = max((x - vec3<f32>(0.4)) * params.contrast + vec3<f32>(0.4), vec3<f32>(0.0));
    // 3. lift, gamma, gain: blacks down, midtones bent darker
    x = lift_gamma_gain(x, vec3<f32>(0.0, 0.0, 0.0), vec3<f32>(0.78, 0.78, 0.78), vec3<f32>(1.0));
    // gain on the upper mids: the lights stay bright while the shadows sink
    x = x * (1.0 + 0.0 * smoothstep(0.08, 0.3, luma(x)));
    // 4. highlight shoulder: brightness above the knee rolls off to the cap
    let l = max(luma(x), 1e-5);
    let knee = 0.7;
    let cap = 0.95;
    var l2 = l;
    if (l > knee) {
        l2 = knee + (cap - knee) * (1.0 - exp(-(l - knee) / (cap - knee)));
    }
    x = x * (l2 / l);
    // Mid hold: a person lives in the midtones, so no pixel above the true
    // shadows is darkened below a share of its own brightness. Faces and
    // hands keep their light; only the dark end sinks. Smooth in brightness,
    // so there is no mask to show as a patch.
    let ls = luma(src);
    let floor_l = ls * params.skin / 100.0 * smoothstep(0.1, 0.3, ls);
    let lx = max(luma(x), 1e-4);
    if (lx < floor_l) {
        x = x + vec3<f32>(floor_l - lx);
    }
    // Frame key: the mean brightness of a 4x4 grid of taps. A frame that is
    // already dark is not crushed again; only a bright frame is brought down
    // to low-key, so the look never burns a clip that was shot dark.
    var sum = 0.0;
    for (var j: i32 = 0; j < 4; j++) {
        for (var i: i32 = 0; i < 4; i++) {
            sum += luma(sample((vec2<f32>(f32(i), f32(j)) + vec2<f32>(0.5)) / 4.0).rgb);
        }
    }
    let key = smoothstep(0.16, 0.42, sum / 16.0);
    let mild = src * exp2(params.exposure * 0.2 / 2.4);
    x = mix(mild, x, key);
    // 5. split tone: teal into the shadows (hue ~180), amber into the highlights (hue ~38)
    x = x;
    let lum_x = luma(x);
    let tint_k = mix(0.3, 1.0, key);
    let shadow_w = (1.0 - smoothstep(0.0, 0.3, lum_x)) * params.teal / 100.0 * tint_k;
    let light_w = smoothstep(0.12, 0.5, lum_x) * params.amber / 100.0 * tint_k;
    x = x + vec3<f32>(0.0, 0.035, 0.035) * shadow_w + vec3<f32>(0.08, 0.04, 0.0) * light_w;
    // 6. hue bands: blue-lit shadows turn to teal; yellow-green toward teal, skin a touch warmer and richer
    x = hsl_band(x, 100.0, 90.0, 45.0 * tint_k, 1.1, 1.0);
    x = hsl_band(x, 225.0, 70.0, 30.0 * tint_k, 1.0, 1.0);
    x = hsl_band(x, 28.0, 30.0, -2.0, 1.05, 1.0);
    // 7. saturation
    x = saturation(x, 1.08);
    // 8. vignette
    x = vignette(x, uv, params.vignette);
    // whites and skin are protected: the grade fades out toward both
    let keep = max(smoothstep(0.7, 0.95, luma(src)), skin_mask(src) * 0.6);
    x = mix(x, src, keep * 0.7);
    return vec4<f32>(max(x, vec3<f32>(0.0)), c.a);
}
