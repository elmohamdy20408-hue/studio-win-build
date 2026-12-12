struct Params { softness: f32 }

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let a = from_at(uv);
    let b = to_at(uv);
    let l = dot(b.rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
    let s = max(params.softness * 0.01, 0.01);
    let t = progress * (1.0 + s) - s;
    let m = clamp((t - (1.0 - clamp(l, 0.0, 1.0)) * (1.0 - s)) / s + 0.5, 0.0, 1.0);
    return mix(a, b, select(m, 1.0, progress >= 1.0));
}
