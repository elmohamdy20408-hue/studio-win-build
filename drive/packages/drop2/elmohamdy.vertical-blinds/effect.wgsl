// Elmohamdy Studio transition, generated from a recipe.
// Fourteen vertical slats open left to right.
// Fourteen vertical slats.
fn mask(uv: vec2<f32>, p: f32) -> f32 {
    let n = 14.0;
    let local = fract(uv.x * n);
    return clamp((p * 1.02 - local) * 40.0 + 0.5, 0.0, 1.0);
}

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let p = smoothstep(0.0, 1.0, progress);
    let w = clamp(mask(uv, p), 0.0, 1.0);
    return mix(from_at(uv), to_at(uv), w);
}
