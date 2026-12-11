// Elmohamdy Studio transition, generated from a recipe.
// A five point star grows out of the centre of the frame.
fn mask(uv: vec2<f32>, p: f32) -> f32 {
    let c = uv - vec2<f32>(0.5);
    let a = atan2(c.y, c.x);
    let r = length(c) * 1.414;
    let edge = 0.34 + 0.10 * cos(5.0 * a);
    let d = (r / edge) / 3.0;
    return clamp((p * 1.05 - d) * 30.0 + 0.5, 0.0, 1.0);
}

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let p = smoothstep(0.0, 1.0, progress);
    let w = clamp(mask(uv, p), 0.0, 1.0);
    return mix(from_at(uv), to_at(uv), w);
}
