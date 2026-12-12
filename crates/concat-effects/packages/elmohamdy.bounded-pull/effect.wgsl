// SPDX-License-Identifier: AGPL-3.0-or-later
// Original Studio-host variant of our quartic inverse field.
// The continuous-field sufficient cap is not a floating-point proof,
// aliasing bound, aesthetic guarantee, or multi-effect-stack guarantee.
struct Params { x: f32, y: f32, dx: f32, dy: f32, radius: f32, strength: f32 }

fn pull_tap(at: vec2<i32>) -> vec4<f32> {
    let size = vec2<i32>(frame.size);
    if (any(at < vec2<i32>(0)) || any(at >= size)) {
        return vec4<f32>(0.0);
    }
    let c = textureLoad(source, at, 0);
    return vec4<f32>(c.rgb * c.a, c.a);
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let offset = vec2<f32>(params.dx, params.dy) / 100.0;
    let requested = params.strength / 100.0;
    if (requested == 0.0 || all(offset == vec2<f32>(0.0))) {
        return sample(uv);
    }
    let radius = max(params.radius / 100.0, 0.01);
    let short_side = min(frame.size.x, frame.size.y);
    let centre = vec2<f32>(params.x, params.y) / 100.0;
    let distance = (uv - centre) * frame.size / short_side;
    let q = dot(distance, distance) / (radius * radius);
    if (q >= 1.0) { return sample(uv); }
    let weight = (1.0 - q) * (1.0 - q);
    // sup ||grad weight|| = 8/(3 sqrt(3) radius). Small f32 margin.
    let raw_bound = 1.53960071784 * length(offset) * requested / radius;
    let scale = min(1.0, 0.79999 / max(raw_bound, 0.0000001));
    let p = uv * frame.size - vec2<f32>(0.5) - offset * short_side * requested * scale * weight;
    let first = vec2<i32>(floor(p));
    let fraction = fract(p);
    let top = mix(pull_tap(first), pull_tap(first + vec2<i32>(1, 0)), fraction.x);
    let bottom = mix(pull_tap(first + vec2<i32>(0, 1)), pull_tap(first + vec2<i32>(1, 1)), fraction.x);
    let c = mix(top, bottom, fraction.y);
    if (c.a <= 0.0) { return vec4<f32>(0.0); }
    return vec4<f32>(c.rgb / c.a, c.a);
}
