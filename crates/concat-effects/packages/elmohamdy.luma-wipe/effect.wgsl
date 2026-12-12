// SPDX-License-Identifier: AGPL-3.0-or-later
// Elmohamdy Studio - Luma Wipe.
//
// The outgoing picture's own luminance drives the reveal: its brightest
// pixels cross into the incoming shot first, its darkest last, with a
// soft band around the cutoff so the edge never reads as a hard mask.
// Bright-first is the fixed direction (a dark-first wipe reads as a fade
// to black and was dropped in testing).

struct Params { softness: f32 }

// Two colours mixed by `w`, premultiplied, in light.
fn blend(a: vec4<f32>, b: vec4<f32>, w: f32) -> vec4<f32> {
    let alpha = mix(a.a, b.a, w);
    let rgb = mix(a.rgb * a.a, b.rgb * b.a, w);
    return vec4<f32>(rgb / max(alpha, 1e-6), alpha);
}

fn transition(uv: vec2<f32>, progress: f32) -> vec4<f32> {
    let p = clamp(progress, 0.0, 1.0);
    // Exact endpoints must not depend on scene luminance or softness.
    if (p <= 0.0) { return from_at(uv); }
    if (p >= 1.0) { return to_at(uv); }
    let s = clamp(params.softness / 100.0, 0.0, 1.0);
    let outgoing = from_at(uv);
    let incoming = to_at(uv);
    // The cutoff sweeps from above white to below black as p runs 0 -> 1.
    let cutoff = (1.0 - p) * (1.0 + s) - s * 0.5;
    let level = luma(outgoing.rgb);
    var w: f32;
    if (s < 1e-4) {
        w = select(0.0, 1.0, level >= cutoff);
    } else {
        w = clamp((level - cutoff) / s, 0.0, 1.0);
    }
    return blend(outgoing, incoming, w);
}

