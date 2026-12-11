// Elmohamdy Studio transition, generated from a recipe.
// Twelve bars fan out from the centre, each one a step behind the last.
fn mask(uv: vec2<f32>, p: f32) -> f32 {
    let c = uv - vec2<f32>(0.5);
    var a = atan2(c.y, c.x) / 6.28318530718;
    if (a < 0.0) { a = a + 1.0; }
    let bar = floor(a * 12.0) / 12.0;
    let r = clamp(length(c) * 1.7, 0.0, 1.0);
    let order = bar * 0.6 + r * 0.4;
    return clamp((p * 1.1 - order) * 30.0 + 0.5, 0.0, 1.0);
}

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let p = smoothstep(0.0, 1.0, progress);
    let w = clamp(mask(uv, p), 0.0, 1.0);
    return mix(from_at(uv), to_at(uv), w);
}
