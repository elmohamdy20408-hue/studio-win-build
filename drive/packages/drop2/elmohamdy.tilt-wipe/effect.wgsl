// Elmohamdy Studio transition, generated from a recipe.
// A tilted edge sweeps across the frame at twenty degrees.
fn mask(uv: vec2<f32>, p: f32) -> f32 {
    let c = cos(0.349); let s = sin(0.349);
    let t = uv.x * c + uv.y * s;
    let order = clamp((t + 0.2) / 1.25, 0.0, 1.0);
    return clamp((p * 1.08 - order) * 40.0 + 0.5, 0.0, 1.0);
}

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let p = smoothstep(0.0, 1.0, progress);
    let w = clamp(mask(uv, p), 0.0, 1.0);
    return mix(from_at(uv), to_at(uv), w);
}
