// Elmohamdy Studio transition, generated from a recipe.
// Squares of the incoming shot arrive in checker order across the frame.
// Eight by eight squares, in checker order.
fn mask(uv: vec2<f32>, p: f32) -> f32 {
    let n = 8.0;
    let i = floor(uv.x * n);
    let j = floor(uv.y * n);
    let c = (vec2<f32>(i, j) + vec2<f32>(0.5)) / n - vec2<f32>(0.5);
    let order = clamp(length(c) * 1.6, 0.0, 1.0);
    return clamp((p * 1.1 - order) * 20.0 + 0.5, 0.0, 1.0);
}

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let p = smoothstep(0.0, 1.0, progress);
    let w = clamp(mask(uv, p), 0.0, 1.0);
    return mix(from_at(uv), to_at(uv), w);
}
