struct Params {
    shadows_red: f32,
    shadows_green: f32,
    shadows_blue: f32,
    midtones_red: f32,
    midtones_green: f32,
    midtones_blue: f32,
    highlights_red: f32,
    highlights_green: f32,
    highlights_blue: f32,
    pinning: f32,
    original: f32,
}
fn bounded(v: f32) -> f32 {
    if ((bitcast<u32>(v) & 0x7f800000u) == 0x7f800000u) { return 0.0; }
    return clamp(v, -100.0, 100.0) / 100.0;
}
fn effect(uv: vec2<f32>) -> vec4<f32> {
    let src = sample(uv);
    let original = max(0.0, bounded(params.original));
    if (original >= 1.0) { return src; }
    let c = clamp(src.rgb, vec3<f32>(0.0), vec3<f32>(1.0));
    let l = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
    let shadow = max(0.0, 1.0 - 2.0 * l);
    let highlight = max(0.0, 2.0 * l - 1.0);
    let middle = 1.0 - shadow - highlight;
    let low = vec3<f32>(bounded(params.shadows_red), bounded(params.shadows_green), bounded(params.shadows_blue));
    let mid = vec3<f32>(bounded(params.midtones_red), bounded(params.midtones_green), bounded(params.midtones_blue));
    let high = vec3<f32>(bounded(params.highlights_red), bounded(params.highlights_green), bounded(params.highlights_blue));
    let shift = 0.25 * (shadow * low + middle * mid + highlight * high);
    if (all(shift == vec3<f32>(0.0))) { return src; }
    var pin = 1.0;
    let amount = max(0.0, bounded(params.pinning));
    if (amount > 0.0) { pin = min(1.0, 4.0 * l * (1.0 - l) / max(amount, 0.01)); }
    return vec4<f32>(mix(clamp(c + shift * pin, vec3<f32>(0.0), vec3<f32>(1.0)), c, original), src.a);
}
