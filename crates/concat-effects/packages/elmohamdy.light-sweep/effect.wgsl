// Own compact-band light treatment, scene-linear straight RGBA.
// The host applies the clip's actual aspect ratio, time and parameters.
struct Params {
    amount: f32,
    position: f32,
    width: f32,
    angle: f32,
    speed: f32,
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    // No hidden-RGB edits under transparent pixels, no alpha expansion.
    if (params.amount <= 0.0 || c.a <= 0.0) {
        return c;
    }
    let short_side = max(min(frame.size.x, frame.size.y), 1.0);
    let p = (uv - vec2<f32>(0.5)) * frame.size / short_side;
    let radians = params.angle * 0.017453292519943295;
    let normal = vec2<f32>(cos(radians), sin(radians));
    // Clip-relative one-way travel, not a discontinuously wrapping loop.
    let centre = params.position + params.speed * frame.clip_time;
    let q = abs(dot(p, normal) - centre) / max(params.width, 0.02);
    let core = max(0.0, 1.0 - q * q);
    let band = core * core;
    let light = clamp(params.amount * 0.01, 0.0, 1.0) * band;
    // White light is additive in the linear working space, without
    // clipping highlights/negative channels or multiplying alpha twice.
    return vec4<f32>(c.rgb + vec3<f32>(light), c.a);
}
