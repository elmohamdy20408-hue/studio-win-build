struct Params { x: f32, y: f32, power: f32 }

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    let asp = frame.size.x / frame.size.y;
    let src = vec2<f32>(params.x, params.y) * 0.01;
    let d = (uv - src) * vec2<f32>(asp, 1.0);
    let r = length(d);
    let core = exp(-r * r * 90.0);
    let halo = exp(-r * 6.0) * 0.25;
    let streak = exp(-abs(d.y) * 40.0) * exp(-abs(d.x) * 2.5) * 0.3;
    let mirror = (vec2<f32>(0.5) - src) * 2.0 + src;
    let m = (uv - mirror) * vec2<f32>(asp, 1.0);
    let ghost = exp(-dot(m, m) * 500.0) * 0.35;
    let l = (core + halo + streak + ghost) * params.power * 0.01;
    return vec4<f32>(c.rgb + vec3<f32>(l, l * 0.9, l * 0.75), c.a);
}
