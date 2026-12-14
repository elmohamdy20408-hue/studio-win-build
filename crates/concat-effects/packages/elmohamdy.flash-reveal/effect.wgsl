// Elmohamdy Studio transition, generated from a recipe.
// A short flash at the cut, then the incoming shot is simply there.
fn mask(uv: vec2<f32>, p: f32) -> f32 {
    let c = uv - vec2<f32>(0.5);
    let d = length(c) * 1.42;
    return clamp((p * 1.25 - d) * 25.0 + 0.5, 0.0, 1.0);
}

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let p = smoothstep(0.0, 1.0, progress);
    let w = clamp(mask(uv, p), 0.0, 1.0);
    return mix(from_at(uv), to_at(uv), w);
}
