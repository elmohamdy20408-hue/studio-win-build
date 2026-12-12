// SPDX-License-Identifier: AGPL-3.0-or-later
// Elmohamdy Studio - Spot Pop.
//
// An original combination built for the Studio: a spotlight falloff
// (caption-emphasis craft), a vibrance that lifts quiet colours more
// than loud ones (colour-motion craft; not a skin or gamut guarantee), and a highlight shoulder so the lift rolls off past white
// instead of clipping. One focal point, one move.

struct Params {
    x: f32,
    y: f32,
    radius: f32,
    lift: f32,
    vibrance: f32,
}

// Above white, ease toward 3 instead of running off: the working space
// is extended, so highlights keep their hue.
fn shoulder(c: f32) -> f32 {
    if (c <= 1.0) {
        return c;
    }
    let over = c - 1.0;
    return 1.0 + over / (1.0 + 0.5 * over);
}

fn effect(uv: vec2<f32>) -> vec4<f32> {
    let c = sample(uv);
    // With both controls off, preserve extended-range light unchanged.
    if (params.lift == 0.0 && params.vibrance == 0.0) {
        return c;
    }
    let centre = vec2<f32>(params.x / 100.0, params.y / 100.0);
    let r = max(params.radius / 100.0, 0.01);
    // Soft disc: full strength to half the radius, eased to none at it.
    // Radius is relative to the short side, so the disc stays circular.
    let aspect = frame.size / min(frame.size.x, frame.size.y);
    let d = length((uv - centre) * aspect);
    let w = 1.0 - smoothstep(r * 0.5, r, d);
    let gain = 1.0 + (params.lift / 100.0) * w;
    let lifted = c.rgb * gain;
    // Vibrance: the quieter the colour, the more it is pushed.
    let level = luma(lifted);
    let sat = max(lifted.r, max(lifted.g, lifted.b)) - min(lifted.r, min(lifted.g, lifted.b));
    let boost = 1.0 + (params.vibrance / 100.0) * max(1.0 - sat, 0.0);
    let mixed = vec3<f32>(level) + (lifted - vec3<f32>(level)) * boost;
    return vec4<f32>(
        shoulder(mixed.r),
        shoulder(mixed.g),
        shoulder(mixed.b),
        c.a,
    );
}
