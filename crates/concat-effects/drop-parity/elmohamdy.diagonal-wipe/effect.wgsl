// Elmohamdy Studio transition, generated from a recipe.
// A soft edge travels corner to corner at forty-five degrees.
// A forty-five degree edge travelling corner to corner.
fn mask(uv: vec2<f32>, p: f32) -> f32 {
    let d = (uv.x + uv.y) * 0.5;
    return clamp((p * 1.05 - d) * 40.0 + 0.5, 0.0, 1.0);
}

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let p = smoothstep(0.0, 1.0, progress);
    let w = clamp(mask(uv, p), 0.0, 1.0);
    return mix(from_at(uv), to_at(uv), w);
}
