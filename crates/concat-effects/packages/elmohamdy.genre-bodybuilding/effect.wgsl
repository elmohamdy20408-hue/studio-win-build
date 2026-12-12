// Elmohamdy Studio genre preset. One parametric grade kernel: warmth,
// shadow lift, contrast around a video pivot, luma saturation; "amount"
// lerps from the untouched frame to the full genre look.
// Manifest space=display supplies BT.1886-encoded RGB; the engine handles
// the working-space conversion. Highlights stay extended above SDR white. Never apply the .45 video pivot in linear light.
struct Params {
    amount: f32,
    warmth: f32,
    contrast: f32,
    saturation: f32,
    lift: f32,
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let a = clamp(params.amount / 100.0, 0.0, 1.0);
    var rgb = c.rgb;
    // Warmth: raise red, lower blue, touch of green for skin-friendly warmth.
    let w = params.warmth / 100.0 * 0.15;
    rgb = max(rgb + vec3<f32>(w, w * 0.3, -w), vec3<f32>(0.0));
    // Lift: raise or crush the floor.
    let l = params.lift / 100.0 * 0.20;
    rgb = max(rgb + vec3<f32>(l), vec3<f32>(0.0));
    // Contrast around a 0.45 video pivot.
    let k = max(1.0 + params.contrast / 100.0, 0.0);
    rgb = max((rgb - vec3<f32>(0.45)) * k + vec3<f32>(0.45), vec3<f32>(0.0));
    // Saturation on rec709 luma.
    let luma = max(dot(rgb, vec3<f32>(0.2126, 0.7152, 0.0722)), 0.0);
    let s = max(1.0 + params.saturation / 100.0, 0.0);
    rgb = max(vec3<f32>(luma) + (rgb - vec3<f32>(luma)) * s, vec3<f32>(0.0));
    return vec4<f32>(mix(c.rgb, rgb, a), c.a);
}
