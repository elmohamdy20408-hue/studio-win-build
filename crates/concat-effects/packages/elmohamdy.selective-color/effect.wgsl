// Independent Studio-native SDR range adjustment. Not Adobe parity.
struct Params {
    reds_cyan: f32,
    reds_magenta: f32,
    reds_yellow: f32,
    reds_black: f32,
    yellows_cyan: f32,
    yellows_magenta: f32,
    yellows_yellow: f32,
    yellows_black: f32,
    greens_cyan: f32,
    greens_magenta: f32,
    greens_yellow: f32,
    greens_black: f32,
    cyans_cyan: f32,
    cyans_magenta: f32,
    cyans_yellow: f32,
    cyans_black: f32,
    blues_cyan: f32,
    blues_magenta: f32,
    blues_yellow: f32,
    blues_black: f32,
    magentas_cyan: f32,
    magentas_magenta: f32,
    magentas_yellow: f32,
    magentas_black: f32,
    whites_cyan: f32,
    whites_magenta: f32,
    whites_yellow: f32,
    whites_black: f32,
    neutrals_cyan: f32,
    neutrals_magenta: f32,
    neutrals_yellow: f32,
    neutrals_black: f32,
    blacks_cyan: f32,
    blacks_magenta: f32,
    blacks_yellow: f32,
    blacks_black: f32,
    original: f32,
}

fn knob(v: f32) -> f32 {
    // Normal Studio commands reject non-finite controls before this point.
    // Defend the low-level pass API too: NaN/inf are neutral, finite values clamp.
    if ((bitcast<u32>(v) & 0x7f800000u) == 0x7f800000u) { return 0.0; }
    return clamp(v, -100.0, 100.0) / 100.0;
}
fn delta(c: f32, m: f32, y: f32, k: f32) -> vec3<f32> {
    return -vec3<f32>(knob(c), knob(m), knob(y)) * 0.25 - vec3<f32>(knob(k) * 0.1);
}
fn hue_weight(h: f32, center: f32, saturation: f32) -> f32 {
    let raw = abs(h - center);
    let distance = min(raw, 360.0 - raw);
    return max(0.0, 1.0 - distance / 60.0) * saturation;
}
fn effect(uv: vec2<f32>) -> vec4<f32> {
    let src = sample(uv);
    let original = max(0.0, knob(params.original));
    if (original >= 1.0) { return src; }
    let c = clamp(src.rgb, vec3<f32>(0.0), vec3<f32>(1.0));
    let high = max(c.r, max(c.g, c.b));
    let low = min(c.r, min(c.g, c.b));
    let chroma = high - low;
    let lightness = (high + low) * 0.5;
    var hue = 0.0;
    var saturation = 0.0;
    if (chroma > 0.000001) {
        saturation = chroma / max(0.000001, 1.0 - abs(2.0 * lightness - 1.0));
        if (high == c.r) { hue = (c.g - c.b) / chroma; }
        else if (high == c.g) { hue = 2.0 + (c.b - c.r) / chroma; }
        else { hue = 4.0 + (c.r - c.g) / chroma; }
        hue = fract(hue / 6.0) * 360.0;
    }
    var shift = vec3<f32>(0.0);
    shift += hue_weight(hue, 0.0, saturation) * delta(params.reds_cyan, params.reds_magenta, params.reds_yellow, params.reds_black);
    shift += hue_weight(hue, 60.0, saturation) * delta(params.yellows_cyan, params.yellows_magenta, params.yellows_yellow, params.yellows_black);
    shift += hue_weight(hue, 120.0, saturation) * delta(params.greens_cyan, params.greens_magenta, params.greens_yellow, params.greens_black);
    shift += hue_weight(hue, 180.0, saturation) * delta(params.cyans_cyan, params.cyans_magenta, params.cyans_yellow, params.cyans_black);
    shift += hue_weight(hue, 240.0, saturation) * delta(params.blues_cyan, params.blues_magenta, params.blues_yellow, params.blues_black);
    shift += hue_weight(hue, 300.0, saturation) * delta(params.magentas_cyan, params.magentas_magenta, params.magentas_yellow, params.magentas_black);
    shift += max(0.0, 2.0 * lightness - 1.0) * delta(params.whites_cyan, params.whites_magenta, params.whites_yellow, params.whites_black);
    shift += max(0.0, 1.0 - abs(2.0 * lightness - 1.0) * 2.0) * delta(params.neutrals_cyan, params.neutrals_magenta, params.neutrals_yellow, params.neutrals_black);
    shift += max(0.0, 1.0 - 2.0 * lightness) * delta(params.blacks_cyan, params.blacks_magenta, params.blacks_yellow, params.blacks_black);
    if (all(shift == vec3<f32>(0.0))) { return src; }
    let corrected = clamp(c + shift, vec3<f32>(0.0), vec3<f32>(1.0));
    return vec4<f32>(mix(corrected, c, original), src.a);
}
