// Red, green and blue pull apart toward the edges of the frame.
fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = uv - vec2<f32>(0.5);
    let k = length(c) * 0.020;
    let r = sample(uv + c * k).r;
    let g = sample(uv).g;
    let b = sample(uv - c * k).b;
    let a = sample(uv).a;
    return vec4<f32>(vec3<f32>(r, g, b), a);
}
