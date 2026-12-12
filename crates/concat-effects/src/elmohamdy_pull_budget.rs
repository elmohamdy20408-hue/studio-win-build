// SPDX-License-Identifier: AGPL-3.0-or-later
//! Conservative strength budget for the specific quartic inverse-pull field.
//! Not an image-quality or general warp certificate. This is an optional
//! host helper; packages do not call Rust functions from their shaders.

/// A requested displacement field. Centres do not affect its uniform bound.
#[derive(Clone, Copy, Debug)]
pub struct Pull {
    /// Horizontal offset in the same units as radius.
    pub dx: f64,
    /// Vertical offset in the same units as radius.
    pub dy: f64,
    /// Support radius, positive.
    pub radius: f64,
    /// Requested multiplier, zero to one.
    pub strength: f64,
}

/// Uniformly capped strengths and their computed displacement bound.
#[derive(Clone, Debug)]
pub struct LimitedPulls {
    /// Common factor applied to every requested strength.
    pub scale: f64,
    /// Effective strengths in input order.
    pub strengths: Vec<f64>,
    /// Upper bound on the Lipschitz constant of summed displacement.
    pub displacement_bound: f64,
}

fn in_range(x: f64, lo: f64, hi: f64) -> bool {
    x.is_finite() && (lo..=hi).contains(&x)
}

fn sum(values: impl Iterator<Item = f64>) -> f64 {
    let (mut total, mut correction) = (0.0, 0.0);
    for value in values {
        let adjusted = value - correction;
        let next = total + adjusted;
        correction = (next - total) - adjusted;
        total = next;
    }
    total
}

/// For F(p)=p-sum(offset*s*max(0,1-distance_squared/radius_squared)^2),
/// max gradient of one radial weight is K/radius, K=8/(3*sqrt(3)).
/// Sum K*offset_norm*s/radius <= budget < 1 implies the continuous map
/// separates points by at least (1-budget) times their original distance.
/// This claim excludes rasterization, other added warps and numeric proof.
pub fn limit_pulls(fields: &[Pull], budget: f64) -> Result<LimitedPulls, &'static str> {
    if !in_range(budget, 0.01, 0.95) || fields.len() > 64 {
        return Err("budget must be finite in 0.01..=0.95; at most 64 fields");
    }
    let k = 8.0 / (3.0 * 3.0_f64.sqrt());
    let mut coefficients = Vec::with_capacity(fields.len());
    for field in fields {
        if !in_range(field.dx, -2048.0, 2048.0)
            || !in_range(field.dy, -2048.0, 2048.0)
            || !in_range(field.radius, 0.1, 4096.0)
            || !in_range(field.strength, 0.0, 1.0)
        {
            return Err("invalid finite pull offset/radius/strength");
        }
        coefficients.push(k * field.dx.hypot(field.dy) / field.radius);
    }
    let raw = sum(coefficients.iter().zip(fields).map(|(c, f)| c * f.strength));
    let mut scale = if raw > budget {
        (budget / raw).next_down()
    } else {
        1.0
    };
    // Recheck the rounded result instead of assuming one downward ULP is
    // always sufficient. No interval arithmetic / formal floating-point proof.
    for _ in 0..16 {
        let strengths: Vec<f64> = fields.iter().map(|f| f.strength * scale).collect();
        let bound = sum(coefficients.iter().zip(&strengths).map(|(c, s)| c * s));
        if bound <= budget {
            return Ok(LimitedPulls {
                scale,
                strengths,
                displacement_bound: bound,
            });
        }
        scale = scale.next_down();
    }
    Err("could not satisfy the rounded numerical budget")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(dx: f64, dy: f64, radius: f64, strength: f64) -> Pull {
        Pull {
            dx,
            dy,
            radius,
            strength,
        }
    }

    #[test]
    fn supplied_port_vectors_hold() {
        let empty = limit_pulls(&[], 0.8).unwrap();
        assert_eq!(empty.scale, 1.0);
        assert_eq!(empty.displacement_bound, 0.0);
        assert!(empty.strengths.is_empty());
        let zero = limit_pulls(&[field(0.0, 0.0, 10.0, 1.0)], 0.8).unwrap();
        assert_eq!(zero.strengths, vec![1.0]);
        let cap = limit_pulls(&[field(100.0, 0.0, 100.0, 1.0)], 0.5).unwrap();
        assert!((cap.scale - 0.3247595264191645).abs() < 1e-14);
        assert!((cap.displacement_bound - 0.5).abs() < 1e-14);
        assert!(cap.displacement_bound <= 0.5);
    }

    #[test]
    fn mixed_fields_preserve_strength_ratio_and_small_fields() {
        let small = limit_pulls(&[field(1.0, 2.0, 100.0, 0.5)], 0.8).unwrap();
        assert_eq!(small.strengths, vec![0.5]);
        let cap = limit_pulls(
            &[field(100.0, 0.0, 30.0, 1.0), field(50.0, 0.0, 30.0, 0.2)],
            0.8,
        )
        .unwrap();
        assert!((cap.strengths[0] / cap.strengths[1] - 5.0).abs() < 1e-14);
        assert!(cap.displacement_bound <= 0.8);
    }

    #[test]
    fn nonfinite_and_out_of_contract_parameters_fail() {
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, 0.0, 1.0] {
            assert!(limit_pulls(&[], bad).is_err());
        }
        for bad in [
            field(0.0, 0.0, 0.0, 1.0),
            field(2049.0, 0.0, 1.0, 1.0),
            field(0.0, 0.0, 1.0, f64::NAN),
        ] {
            assert!(limit_pulls(&[bad], 0.8).is_err());
        }
        assert!(limit_pulls(&[field(0.0, 0.0, 1.0, 1.0); 65], 0.8).is_err());
    }

    #[test]
    fn radial_derivative_bound_holds_at_analytic_extremum_and_samples() {
        let k = 8.0 / (3.0 * 3.0_f64.sqrt());
        let peak = 1.0 / 3.0_f64.sqrt();
        assert!((4.0 * peak * (1.0 - peak * peak) - k).abs() < 1e-14);
        for step in 0..=10000 {
            let r = f64::from(step) / 10000.0;
            assert!(4.0 * r * (1.0 - r * r) <= k + 1e-14);
        }
    }

    // Deterministic local generator, no external test dependency.
    fn random(state: &mut u64) -> f64 {
        *state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
        ((*state >> 11) as f64) / ((1u64 << 53) as f64)
    }

    #[test]
    fn five_hundred_schedules_stay_in_their_rounded_budget() {
        let mut seed = 219u64;
        for n in 0..500 {
            let fields: Vec<Pull> = (0..n % 65)
                .map(|_| {
                    field(
                        random(&mut seed) * 4096.0 - 2048.0,
                        random(&mut seed) * 4096.0 - 2048.0,
                        0.1 + random(&mut seed) * 4095.9,
                        random(&mut seed),
                    )
                })
                .collect();
            let budget = 0.01 + random(&mut seed) * 0.94;
            let capped = limit_pulls(&fields, budget).unwrap();
            assert!(capped.displacement_bound <= budget);
            for (original, strength) in fields.iter().zip(capped.strengths) {
                assert!((0.0..=original.strength).contains(&strength));
            }
        }
    }

    #[test]
    fn four_thousand_point_pairs_obey_the_continuous_distance_bound() {
        let mut seed = 512u64;
        for _ in 0..40 {
            let fields: Vec<Pull> = (0..3)
                .map(|_| {
                    field(
                        random(&mut seed) * 160.0 - 80.0,
                        random(&mut seed) * 160.0 - 80.0,
                        20.0 + random(&mut seed) * 80.0,
                        random(&mut seed),
                    )
                })
                .collect();
            let centres: Vec<[f64; 2]> = (0..3)
                .map(|_| {
                    [
                        random(&mut seed) * 40.0 - 20.0,
                        random(&mut seed) * 40.0 - 20.0,
                    ]
                })
                .collect();
            let capped = limit_pulls(&fields, 0.8).unwrap();
            let map = |p: [f64; 2]| {
                let mut out = p;
                for ((f, c), strength) in fields.iter().zip(&centres).zip(&capped.strengths) {
                    let q = ((p[0] - c[0]).powi(2) + (p[1] - c[1]).powi(2)) / f.radius.powi(2);
                    let w = (1.0 - q).max(0.0).powi(2);
                    out[0] -= f.dx * strength * w;
                    out[1] -= f.dy * strength * w;
                }
                out
            };
            for _ in 0..100 {
                let p = [
                    random(&mut seed) * 200.0 - 100.0,
                    random(&mut seed) * 200.0 - 100.0,
                ];
                let q = [
                    random(&mut seed) * 200.0 - 100.0,
                    random(&mut seed) * 200.0 - 100.0,
                ];
                let fp = map(p);
                let fq = map(q);
                let separation = (p[0] - q[0]).hypot(p[1] - q[1]);
                let mapped = (fp[0] - fq[0]).hypot(fp[1] - fq[1]);
                assert!(mapped + 1e-12 >= 0.2 * separation);
            }
        }
    }
}
