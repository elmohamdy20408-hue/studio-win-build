# Helper round notes (verified early), 2026-11-20 — stabilization + selective car grade

## Stabilization
- Gaussian/LPF smoothing of the trajectory is the baseline, but do NOT use plain cumulative dx/dy/dtheta sums or an unspecified inverse.
- Fix the convention in tests first: M_t maps previous-frame -> current-frame points; T_t = M_t * T_(t-1).
- With desired smooth path S_t: forward correction W_t = S_t * inverse(T_t); an inverse-map sampler uses inverse(W_t).
- Reference: OpenCV videostab motion models — https://docs.opencv.org/5.0/extra_modules/videostab_motion.html

## Selective car grade
- No color space alone isolates one car from same-colored background: use a spatial mask PLUS a soft color key.
- Do not average masks over time without warping (leaves trails).
