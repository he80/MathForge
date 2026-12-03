//! Numeric methods behind `root`, solve blocks, integrals and derivatives (BLUEPRINT §2.3
//! "Numeric solvers"). Plain `f64` in, plain `f64` out: units are handled by the evaluator,
//! which nondimensionalizes before calling in here.

/// Brent's method on a bracket `[a, b]` with `f(a)·f(b) < 0`. Returns the root.
pub fn brent(
    f: &mut dyn FnMut(f64) -> Option<f64>,
    mut a: f64,
    mut b: f64,
    mut fa: f64,
    mut fb: f64,
) -> Option<f64> {
    if fa == 0.0 {
        return Some(a);
    }
    if fb == 0.0 {
        return Some(b);
    }
    if fa.signum() == fb.signum() {
        return None;
    }
    let (mut c, mut fc) = (a, fa);
    let mut d = b - a;
    let mut e = d;
    for _ in 0..200 {
        if fb.signum() == fc.signum() {
            c = a;
            fc = fa;
            d = b - a;
            e = d;
        }
        if fc.abs() < fb.abs() {
            a = b;
            b = c;
            c = a;
            fa = fb;
            fb = fc;
            fc = fa;
        }
        let tol = 2.0 * f64::EPSILON * b.abs() + 1e-300;
        let m = 0.5 * (c - b);
        if m.abs() <= tol || fb == 0.0 {
            return Some(b);
        }
        if e.abs() >= tol && fa.abs() > fb.abs() {
            // Inverse quadratic interpolation (secant when only two points differ).
            let s = fb / fa;
            let (mut p, mut q) = if a == c {
                (2.0 * m * s, 1.0 - s)
            } else {
                let q = fa / fc;
                let r = fb / fc;
                (
                    s * (2.0 * m * q * (q - r) - (b - a) * (r - 1.0)),
                    (q - 1.0) * (r - 1.0) * (s - 1.0),
                )
            };
            if p > 0.0 {
                q = -q;
            } else {
                p = -p;
            }
            if 2.0 * p < (3.0 * m * q - (tol * q).abs()).min((e * q).abs()) {
                e = d;
                d = p / q;
            } else {
                d = m;
                e = m;
            }
        } else {
            d = m;
            e = m;
        }
        a = b;
        fa = fb;
        b += if d.abs() > tol { d } else { tol.copysign(m) };
        fb = f(b)?;
    }
    Some(b)
}

/// A sign change of `f` in `[a, b]`: the ends, else the first of `n` equal steps from `a`.
/// Returns `(x0, x1, f(x0), f(x1))`, or an exact zero as `(x, x, 0, 0)`.
pub fn scan_bracket(
    f: &mut dyn FnMut(f64) -> Option<f64>,
    a: f64,
    b: f64,
    n: usize,
) -> Option<(f64, f64, f64, f64)> {
    let mut prev: Option<(f64, f64)> = None;
    for i in 0..=n {
        let x = a + (b - a) * i as f64 / n as f64;
        let Some(fx) = f(x).filter(|v| v.is_finite()) else {
            prev = None;
            continue;
        };
        if fx == 0.0 {
            return Some((x, x, 0.0, 0.0));
        }
        if let Some((px, pf)) = prev {
            if pf.signum() != fx.signum() {
                return Some((px, x, pf, fx));
            }
        }
        prev = Some((x, fx));
    }
    None
}

/// A sign change near `x0`, searching outward in growing steps (`scale/100`, doubling) on both
/// sides, so the bracket found is the one nearest the guess.
pub fn bracket_near(
    f: &mut dyn FnMut(f64) -> Option<f64>,
    x0: f64,
    scale: f64,
) -> Option<(f64, f64, f64, f64)> {
    let f0 = f(x0).filter(|v| v.is_finite())?;
    if f0 == 0.0 {
        return Some((x0, x0, 0.0, 0.0));
    }
    let mut last = [(x0, f0), (x0, f0)];
    let mut h = scale.abs().max(f64::MIN_POSITIVE) / 100.0;
    for _ in 0..80 {
        for (side, dir) in [(0, 1.0), (1, -1.0)] {
            let x = x0 + dir * h;
            if let Some(fx) = f(x).filter(|v| v.is_finite()) {
                if fx == 0.0 {
                    return Some((x, x, 0.0, 0.0));
                }
                let (px, pf) = last[side];
                if pf.signum() != fx.signum() {
                    return Some(if px < x {
                        (px, x, pf, fx)
                    } else {
                        (x, px, fx, pf)
                    });
                }
                last[side] = (x, fx);
            }
        }
        h *= 2.0;
        if !h.is_finite() {
            break;
        }
    }
    None
}

// Gauss–Kronrod 7–15 nodes and weights (QUADPACK `qk15`).
const XGK: [f64; 8] = [
    0.991_455_371_120_812_6,
    0.949_107_912_342_758_5,
    0.864_864_423_359_769_1,
    0.741_531_185_599_394_4,
    0.586_087_235_467_691_1,
    0.405_845_151_377_397_2,
    0.207_784_955_007_898_5,
    0.0,
];
const WGK: [f64; 8] = [
    0.022_935_322_010_529_22,
    0.063_092_092_629_978_55,
    0.104_790_010_322_250_2,
    0.140_653_259_715_525_9,
    0.169_004_726_639_267_9,
    0.190_350_578_064_785_4,
    0.204_432_940_075_298_9,
    0.209_482_141_084_727_8,
];
const WG: [f64; 4] = [
    0.129_484_966_168_869_7,
    0.279_705_391_489_276_7,
    0.381_830_050_505_118_9,
    0.417_959_183_673_469_4,
];

/// One G7K15 panel: `(Kronrod estimate, |Kronrod − Gauss|)`.
fn gk15<E>(f: &mut dyn FnMut(f64) -> Result<f64, E>, a: f64, b: f64) -> Result<(f64, f64), E> {
    let c = 0.5 * (a + b);
    let h = 0.5 * (b - a);
    let fc = f(c)?;
    let mut k = fc * WGK[7];
    let mut g = fc * WG[3];
    for j in 0..7 {
        let x = h * XGK[j];
        let (f1, f2) = (f(c - x)?, f(c + x)?);
        k += WGK[j] * (f1 + f2);
        if j % 2 == 1 {
            g += WG[j / 2] * (f1 + f2);
        }
    }
    Ok((k * h, ((k - g) * h).abs()))
}

/// Adaptive Gauss–Kronrod integral of `f` from `a` to `b` (QUADPACK-style bisection of the
/// panel with the largest error). Endpoints are never evaluated, so integrable endpoint
/// singularities work. Returns `(value, error estimate)`.
pub fn integrate<E>(
    f: &mut dyn FnMut(f64) -> Result<f64, E>,
    a: f64,
    b: f64,
    rel_tol: f64,
) -> Result<(f64, f64), E> {
    if a == b {
        return Ok((0.0, 0.0));
    }
    let mut panels = vec![(a, b, gk15(f, a, b)?)];
    for _ in 0..2000 {
        let total: f64 = panels.iter().map(|p| p.2.0).sum();
        let err: f64 = panels.iter().map(|p| p.2.1).sum();
        if err <= rel_tol * total.abs() || err <= 1e-300 {
            break;
        }
        let (i, _) = panels
            .iter()
            .enumerate()
            .max_by(|x, y| x.1.2.1.total_cmp(&y.1.2.1))
            .expect("at least one panel");
        let (pa, pb, _) = panels.swap_remove(i);
        let m = 0.5 * (pa + pb);
        if m <= pa.min(pb) || m >= pa.max(pb) {
            // Panel too small to split: accept what we have.
            panels.push((pa, pb, gk15(f, pa, pb)?));
            break;
        }
        panels.push((pa, m, gk15(f, pa, m)?));
        panels.push((m, pb, gk15(f, m, pb)?));
    }
    Ok((
        panels.iter().map(|p| p.2.0).sum(),
        panels.iter().map(|p| p.2.1).sum(),
    ))
}

/// Derivative of `f` at `x` by Ridders' extrapolation of central differences, starting from
/// step `h`. Returns `(derivative, error estimate)`.
pub fn derivative<E>(
    f: &mut dyn FnMut(f64) -> Result<f64, E>,
    x: f64,
    h: f64,
) -> Result<(f64, f64), E> {
    const CON: f64 = 1.4;
    const N: usize = 10;
    let mut a = [[0.0f64; N]; N];
    let mut hh = h;
    a[0][0] = (f(x + hh)? - f(x - hh)?) / (2.0 * hh);
    let (mut best, mut err) = (a[0][0], f64::INFINITY);
    for i in 1..N {
        hh /= CON;
        a[0][i] = (f(x + hh)? - f(x - hh)?) / (2.0 * hh);
        let mut fac = CON * CON;
        for j in 1..=i {
            a[j][i] = (a[j - 1][i] * fac - a[j - 1][i - 1]) / (fac - 1.0);
            fac *= CON * CON;
            let e = (a[j][i] - a[j - 1][i])
                .abs()
                .max((a[j][i] - a[j - 1][i - 1]).abs());
            if e <= err {
                err = e;
                best = a[j][i];
            }
        }
        if (a[i][i] - a[i - 1][i - 1]).abs() >= 2.0 * err {
            break;
        }
    }
    Ok((best, err))
}

/// Solves `m·x = rhs` (square) by Gaussian elimination with partial pivoting.
fn linear_solve(mut m: Vec<Vec<f64>>, mut rhs: Vec<f64>) -> Option<Vec<f64>> {
    let n = rhs.len();
    for col in 0..n {
        let piv = (col..n).max_by(|&i, &j| m[i][col].abs().total_cmp(&m[j][col].abs()))?;
        if m[piv][col].abs() < 1e-300 {
            return None;
        }
        m.swap(col, piv);
        rhs.swap(col, piv);
        for row in col + 1..n {
            let k = m[row][col] / m[col][col];
            if k != 0.0 {
                for c in col..n {
                    m[row][c] -= k * m[col][c];
                }
                rhs[row] -= k * rhs[col];
            }
        }
    }
    let mut x = vec![0.0; n];
    for i in (0..n).rev() {
        let s: f64 = (i + 1..n).map(|j| m[i][j] * x[j]).sum();
        x[i] = (rhs[i] - s) / m[i][i];
    }
    Some(x)
}

/// Result of [`solve_system`].
#[derive(Clone, Debug)]
pub struct SystemSolution {
    /// Best point found.
    pub x: Vec<f64>,
    /// Largest |residual| there.
    pub residual: f64,
}

fn norm2(r: &[f64]) -> f64 {
    r.iter().map(|v| v * v).sum()
}

/// Finds `x` with `f(x) ≈ 0` (as many equations as wanted) by Levenberg–Marquardt with a
/// finite-difference Jacobian: Gauss–Newton (= Newton for square systems, converging fast) when
/// steps work, increasingly a damped gradient step when they don't. Expects variables and
/// residuals scaled to order 1. `None` if `f` cannot be evaluated at the start.
pub fn solve_system(
    f: &mut dyn FnMut(&[f64]) -> Option<Vec<f64>>,
    x0: &[f64],
    max_iter: usize,
) -> Option<SystemSolution> {
    let n = x0.len();
    let mut x = x0.to_vec();
    let mut r = f(&x)?;
    let mut lambda = 1e-3;
    for _ in 0..max_iter {
        if r.iter().all(|v| v.abs() <= 1e-14) {
            break;
        }
        // Jacobian by forward differences.
        let mut jac = vec![vec![0.0; n]; r.len()];
        for i in 0..n {
            let h = 1e-7 * x[i].abs().max(1.0);
            let mut xh = x.clone();
            xh[i] += h;
            let Some(rh) = f(&xh) else {
                xh[i] = x[i] - h;
                let rh = f(&xh)?;
                for (j, row) in jac.iter_mut().enumerate() {
                    row[i] = (r[j] - rh[j]) / h;
                }
                continue;
            };
            for (j, row) in jac.iter_mut().enumerate() {
                row[i] = (rh[j] - r[j]) / h;
            }
        }
        // Normal equations: (JᵀJ + λ·diag(JᵀJ)) dx = −Jᵀr.
        let mut jtj = vec![vec![0.0; n]; n];
        let mut jtr = vec![0.0; n];
        for (j, row) in jac.iter().enumerate() {
            for a in 0..n {
                jtr[a] += row[a] * r[j];
                for b in 0..n {
                    jtj[a][b] += row[a] * row[b];
                }
            }
        }
        let mut improved = false;
        while lambda < 1e16 {
            let mut m = jtj.clone();
            for (a, row) in m.iter_mut().enumerate() {
                row[a] += lambda * row[a].max(1e-12);
            }
            let Some(dx) = linear_solve(m, jtr.iter().map(|v| -v).collect()) else {
                lambda *= 10.0;
                continue;
            };
            let trial: Vec<f64> = x.iter().zip(&dx).map(|(a, b)| a + b).collect();
            match f(&trial) {
                Some(rt) if norm2(&rt) < norm2(&r) => {
                    let small = dx
                        .iter()
                        .zip(&trial)
                        .all(|(d, t)| d.abs() <= 1e-15 * t.abs().max(1e-15));
                    x = trial;
                    r = rt;
                    lambda = (lambda / 10.0).max(1e-15);
                    improved = !small;
                    break;
                }
                _ => lambda *= 10.0,
            }
        }
        if !improved {
            break;
        }
    }
    let residual = r.iter().fold(0.0f64, |m, v| m.max(v.abs()));
    Some(SystemSolution { x, residual })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brent_finds_sqrt2() {
        let mut f = |x: f64| Some(x * x - 2.0);
        let r = brent(&mut f, 0.0, 2.0, -2.0, 2.0).unwrap();
        assert!((r - 2f64.sqrt()).abs() < 1e-14, "{r}");
    }

    #[test]
    fn bracket_nearest_the_guess() {
        // Roots at −1 and 3: from a guess of 2.5 the nearer one is 3.
        let mut f = |x: f64| Some((x + 1.0) * (x - 3.0));
        let (a, b, fa, fb) = bracket_near(&mut f, 2.5, 1.0).unwrap();
        let r = brent(&mut f, a, b, fa, fb).unwrap();
        assert!((r - 3.0).abs() < 1e-12, "{r}");
        let mut g = |x: f64| Some(x.sin());
        assert!(scan_bracket(&mut g, 1.0, 2.0, 50).is_none());
        let (a, b, ..) = scan_bracket(&mut g, 2.0, 4.0, 50).unwrap();
        assert!(a < std::f64::consts::PI && b > std::f64::consts::PI);
    }

    #[test]
    fn gauss_kronrod() {
        let mut f = |x: f64| Ok::<f64, ()>(x * x);
        let (v, _) = integrate(&mut f, 0.0, 1.0, 1e-12).unwrap();
        assert!((v - 1.0 / 3.0).abs() < 1e-15);
        // Integrable endpoint singularity: ∫₀¹ 1/√x dx = 2.
        let mut g = |x: f64| Ok::<f64, ()>(1.0 / x.sqrt());
        let (v, _) = integrate(&mut g, 0.0, 1.0, 1e-10).unwrap();
        assert!((v - 2.0).abs() < 1e-7, "{v}");
        let mut s = |x: f64| Ok::<f64, ()>(x.sin());
        let (v, _) = integrate(&mut s, 0.0, std::f64::consts::PI, 1e-12).unwrap();
        assert!((v - 2.0).abs() < 1e-13, "{v}");
    }

    #[test]
    fn ridders() {
        let mut f = |x: f64| Ok::<f64, ()>(x * x * x);
        let (d, _) = derivative(&mut f, 2.0, 0.2).unwrap();
        assert!((d - 12.0).abs() < 1e-10, "{d}");
    }

    #[test]
    fn systems() {
        // x + y = 3, x − y = 1 → (2, 1), linear: one Newton step.
        let mut lin = |v: &[f64]| Some(vec![v[0] + v[1] - 3.0, v[0] - v[1] - 1.0]);
        let s = solve_system(&mut lin, &[0.0, 0.0], 50).unwrap();
        assert!((s.x[0] - 2.0).abs() < 1e-12 && (s.x[1] - 1.0).abs() < 1e-12);
        // Circle and line: x² + y² = 4, y = x → (√2, √2) from (1, 0.5).
        let mut nl = |v: &[f64]| Some(vec![v[0] * v[0] + v[1] * v[1] - 4.0, v[1] - v[0]]);
        let s = solve_system(&mut nl, &[1.0, 0.5], 100).unwrap();
        assert!((s.x[0] - 2f64.sqrt()).abs() < 1e-10, "{:?}", s.x);
        assert!(s.residual < 1e-12);
        // No solution: x² = −1 → best residual stays large.
        let mut none = |v: &[f64]| Some(vec![v[0] * v[0] + 1.0]);
        assert!(solve_system(&mut none, &[1.0], 100).unwrap().residual > 0.5);
    }
}
