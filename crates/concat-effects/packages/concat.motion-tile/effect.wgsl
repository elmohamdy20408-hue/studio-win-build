struct Params { tiles: f32, mirror: f32 }

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let n = max(floor(params.tiles), 1.0);
    let t = uv * n;
    var f = fract(t);
    if (params.mirror > 0.5) {
        let i = floor(t);
        let flip = vec2<f32>(i.x - floor(i.x / 2.0) * 2.0, i.y - floor(i.y / 2.0) * 2.0);
        f = mix(f, vec2<f32>(1.0) - f, flip);
    }
    return sample(clamp(f, vec2<f32>(0.0), vec2<f32>(1.0)));
}
