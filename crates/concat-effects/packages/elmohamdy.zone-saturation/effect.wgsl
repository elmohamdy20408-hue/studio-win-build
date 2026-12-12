// Studio-native SDR zone saturation. Saturation gain per tonal zone on
// smooth luma weights; zones overlap so the grade has no seams.
struct Params {
    shadows: f32,
    midtones: f32,
    highlights: f32,
}

fn zone_weights(l: f32) -> vec3<f32> {
    // Triangular weights centred at 0.0 / 0.5 / 1.0, normalised.
    let w_shadow = clamp(1.0 - l * 2.0, 0.0, 1.0);
    let w_high = clamp(l * 2.0 - 1.0, 0.0, 1.0);
    let w_mid = clamp(1.0 - abs(l - 0.5) * 2.0, 0.0, 1.0);
    let s = max(w_shadow + w_mid + w_high, 1e-5);
    return vec3<f32>(w_shadow, w_mid, w_high) / s;
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let luma = clamp(dot(c.rgb, vec3<f32>(0.2126, 0.7152, 0.0722)), 0.0, 1.0);
    let w = zone_weights(luma);
    let gain = 1.0 + (w.x * params.shadows + w.y * params.midtones + w.z * params.highlights) / 100.0;
    let out_rgb = clamp(vec3<f32>(luma) + (c.rgb - vec3<f32>(luma)) * max(gain, 0.0), vec3<f32>(0.0), vec3<f32>(1.0));
    return vec4<f32>(out_rgb, c.a);
}
