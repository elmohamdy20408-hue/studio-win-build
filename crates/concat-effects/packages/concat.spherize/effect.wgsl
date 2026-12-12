struct Params { amount: f32 }

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = (uv - vec2<f32>(0.5)) * vec2<f32>(frame.size.x / frame.size.y, 1.0);
    let r = length(c);
    let k = params.amount * 0.01;
    let reach = 0.5;
    var s = 1.0;
    if (r < reach && r > 0.0) {
        let n = r / reach;
        s = mix(1.0, pow(n, 1.0 - 0.6 * abs(k)) / n, step(0.0, k)) ;
        s = select(mix(1.0, pow(n, 1.0 + 0.6 * abs(k)) / n, 1.0), s, k >= 0.0);
    }
    let q = c * s / vec2<f32>(frame.size.x / frame.size.y, 1.0) + vec2<f32>(0.5);
    return sample(clamp(q, vec2<f32>(0.0), vec2<f32>(1.0)));
}
