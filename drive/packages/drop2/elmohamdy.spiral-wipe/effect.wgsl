// Elmohamdy Studio transition, generated from a recipe.
// The incoming shot winds in along a spiral from the centre outward.
// A spiral from the centre outward.
fn mask(uv: vec2<f32>, p: f32) -> f32 {
    let c = uv - vec2<f32>(0.5);
    var a = atan2(c.y, c.x) / 6.28318530718;
    if (a < 0.0) { a = a + 1.0; }
    let r = length(c) * 1.414;
    let order = fract(a + r * 1.5);
    return clamp((p * 1.1 - order) * 30.0 + 0.5, 0.0, 1.0);
}

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let p = smoothstep(0.0, 1.0, progress);
    let w = clamp(mask(uv, p), 0.0, 1.0);
    return mix(from_at(uv), to_at(uv), w);
}
