struct Params { amount: f32, mode: f32 }

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let k = params.amount * 0.01 * 0.12;
    let d = uv - vec2<f32>(0.5);
    var acc = vec4<f32>(0.0);
    for (var i = 0; i < 12; i = i + 1) {
        let t = f32(i) / 11.0 - 0.5;
        var q = uv;
        if (params.mode < 0.5) {
            let a = t * k * 6.0;
            let c = cos(a);
            let s = sin(a);
            q = vec2<f32>(d.x * c - d.y * s, d.x * s + d.y * c) + vec2<f32>(0.5);
        } else {
            q = vec2<f32>(0.5) + d * (1.0 - t * k * 2.0);
        }
        acc = acc + sample(clamp(q, vec2<f32>(0.0), vec2<f32>(1.0)));
    }
    return acc / 12.0;
}
