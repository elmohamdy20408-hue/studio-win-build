// SPDX-License-Identifier: AGPL-3.0-or-later
// Elmohamdy Studio - Whip Blur.
//
// A directional motion-blur transition: the outgoing picture slides out
// along +x while a box blur along the same axis swells to the cut's
// middle; the incoming picture slides in from -x with the blur falling
// away. The blur is an average of taps - energy conserving, so the frame
// never brightens or darkens through the cut. The swap is held to the
// blurriest stretch, so the change itself is never seen sharp.

struct Params { strength: f32 }

const TAPS: i32 = 12;

fn bell(p: f32) -> f32 {
    return sin(3.14159265 * clamp(p, 0.0, 1.0));
}

fn blend(a: vec4<f32>, b: vec4<f32>, w: f32) -> vec4<f32> {
    let alpha = mix(a.a, b.a, w);
    let rgb = mix(a.rgb * a.a, b.rgb * b.a, w);
    return vec4<f32>(rgb / max(alpha, 1e-6), alpha);
}

// A picture blurred along +x by `radius` pixels, premultiplied average.
fn smear(from_side: bool, uv: vec2<f32>, radius: f32) -> vec4<f32> {
    var gathered = vec4<f32>(0.0);
    for (var k = 0; k < TAPS; k++) {
        let t = (f32(k) + 0.5) / f32(TAPS) - 0.5;
        let at = uv + vec2<f32>(2.0 * t * radius / frame.size.x, 0.0);
        var c = to_at(at);
        if (from_side) {
            c = from_at(at);
        }
        gathered += vec4<f32>(c.rgb * c.a, c.a);
    }
    let mean = gathered / f32(TAPS);
    return vec4<f32>(mean.rgb / max(mean.a, 1e-6), mean.a);
}

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let p = clamp(progress, 0.0, 1.0);
    // Exact straight-RGBA endpoints, including alpha below the blur floor.
    if (p <= 0.0) { return from_at(uv); }
    if (p >= 1.0) { return to_at(uv); }
    let k = clamp(params.strength / 100.0, 0.0, 1.0);
    let e = p * p * (3.0 - 2.0 * p);
    let shift = k * 0.25 * frame.size.x;
    let radius = bell(p) * k * 0.02 * frame.size.y;
    let outgoing = smear(true, uv + vec2<f32>(e * shift / frame.size.x, 0.0), radius);
    let incoming = smear(false, uv - vec2<f32>((1.0 - e) * shift / frame.size.x, 0.0), radius);
    let w = smoothstep(0.35, 0.65, p);
    return blend(outgoing, incoming, w);
}
