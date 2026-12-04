//! Geometry engine for MathForge (SPEC-011).
//!
//! This crate currently holds the **constraint solver** for CAD mode (SPEC-011 §2.4):
//! points and circles, geometric constraints and dimensions, Levenberg–Marquardt solving
//! from the current positions (minimal change), and degrees-of-freedom analysis that tells
//! under-, fully- and over-constrained sketches apart and finds conflicting constraints.
//!
//! Lengths are in diagram units and angles in radians. Construction objects (midpoint-of,
//! intersection, …), labels and markup arrive with milestone G-M1.

mod linalg;

use std::f64::consts::PI;

/// A point in a sketch.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PointId(usize);

/// A circle in a sketch.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CircleId(usize);

/// A constraint in a sketch.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ConstraintId(usize);

/// A segment (or the line through it), given by two points.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seg(pub PointId, pub PointId);

/// Geometric constraints and dimensions (SPEC-011 §2.4).
#[derive(Clone, Debug, PartialEq)]
pub enum Constraint {
    /// Point fixed at `(x, y)`.
    Fix(PointId, f64, f64),
    /// Two points coincide.
    Coincident(PointId, PointId),
    /// Segment is horizontal.
    Horizontal(Seg),
    /// Segment is vertical.
    Vertical(Seg),
    /// Lines are parallel.
    Parallel(Seg, Seg),
    /// Lines are perpendicular.
    Perpendicular(Seg, Seg),
    /// Segments have equal length.
    EqualLength(Seg, Seg),
    /// Distance between two points (a dimension).
    Distance(PointId, PointId, f64),
    /// Signed angle from the first line to the second, in radians (a dimension).
    Angle(Seg, Seg, f64),
    /// Point lies on the line through a segment.
    OnLine(PointId, Seg),
    /// Point lies on a circle.
    OnCircle(PointId, CircleId),
    /// Circle radius (a dimension).
    Radius(CircleId, f64),
    /// Point is the midpoint of a segment.
    Midpoint(PointId, Seg),
    /// Line is tangent to a circle.
    Tangent(Seg, CircleId),
    /// Circles share a center.
    Concentric(CircleId, CircleId),
    /// Circles have equal radius.
    EqualRadius(CircleId, CircleId),
}

impl Constraint {
    /// An angle dimension given in degrees.
    pub fn angle_deg(a: Seg, b: Seg, degrees: f64) -> Constraint {
        Constraint::Angle(a, b, degrees.to_radians())
    }

    /// The dimension value, if this constraint is a dimension.
    pub fn value(&self) -> Option<f64> {
        match *self {
            Constraint::Distance(_, _, v)
            | Constraint::Angle(_, _, v)
            | Constraint::Radius(_, v) => Some(v),
            _ => None,
        }
    }

    fn with_value(&self, v: f64) -> Option<Constraint> {
        Some(match *self {
            Constraint::Distance(a, b, _) => Constraint::Distance(a, b, v),
            Constraint::Angle(a, b, _) => Constraint::Angle(a, b, v),
            Constraint::Radius(c, _) => Constraint::Radius(c, v),
            _ => return None,
        })
    }
}

/// Status after solving, from the degrees-of-freedom analysis (SPEC-011 §2.4).
#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    /// Solved; `dof` degrees of freedom remain.
    Under {
        /// Remaining degrees of freedom.
        dof: usize,
    },
    /// Solved and fully determined.
    Full,
    /// Solved, but some constraints are redundant (consistent but unnecessary).
    Redundant {
        /// The redundant constraints.
        constraints: Vec<ConstraintId>,
        /// Remaining degrees of freedom.
        dof: usize,
    },
    /// The constraints cannot all be satisfied.
    Conflict {
        /// Constraints involved: removing any one of them makes the sketch solvable.
        constraints: Vec<ConstraintId>,
    },
    /// The solver did not converge from the current state.
    NoConverge,
}

/// Outcome of a solve.
#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    /// Status.
    pub status: Status,
    /// Levenberg–Marquardt iterations used.
    pub iterations: usize,
    /// Final residual norm.
    pub residual: f64,
}

impl Report {
    /// True if the sketch was solved (any status except conflict / no convergence).
    pub fn solved(&self) -> bool {
        !matches!(self.status, Status::Conflict { .. } | Status::NoConverge)
    }
}

const MAX_ITERS: usize = 200;

fn wrap_angle(a: f64) -> f64 {
    let mut a = (a + PI) % (2.0 * PI);
    if a < 0.0 {
        a += 2.0 * PI;
    }
    a - PI
}

fn norm2(r: &[f64]) -> f64 {
    r.iter().map(|v| v * v).sum()
}

/// A 2D constraint sketch.
#[derive(Clone, Debug, Default)]
pub struct Sketch {
    params: Vec<f64>,
    points: Vec<[usize; 2]>,
    circles: Vec<(PointId, usize)>,
    constraints: Vec<Option<Constraint>>,
}

impl Sketch {
    /// An empty sketch.
    pub fn new() -> Sketch {
        Sketch::default()
    }

    /// Adds a free point at `(x, y)`.
    pub fn point(&mut self, x: f64, y: f64) -> PointId {
        let i = self.params.len();
        self.params.extend([x, y]);
        self.points.push([i, i + 1]);
        PointId(self.points.len() - 1)
    }

    /// Adds a circle around `center` with an initial (free) radius.
    pub fn circle(&mut self, center: PointId, radius: f64) -> CircleId {
        self.params.push(radius);
        self.circles.push((center, self.params.len() - 1));
        CircleId(self.circles.len() - 1)
    }

    /// Current position of a point.
    pub fn position(&self, p: PointId) -> (f64, f64) {
        let [i, j] = self.points[p.0];
        (self.params[i], self.params[j])
    }

    /// Current radius of a circle.
    pub fn radius(&self, c: CircleId) -> f64 {
        self.params[self.circles[c.0].1]
    }

    /// Current length of a segment.
    pub fn length(&self, s: Seg) -> f64 {
        let (a, b) = (self.position(s.0), self.position(s.1));
        (b.0 - a.0).hypot(b.1 - a.1)
    }

    /// Current signed angle from line `a` to line `b`, in radians.
    pub fn angle(&self, a: Seg, b: Seg) -> f64 {
        let d = |s: Seg| {
            let (p, q) = (self.position(s.0), self.position(s.1));
            (q.0 - p.0, q.1 - p.1)
        };
        let (u, v) = (d(a), d(b));
        (u.0 * v.1 - u.1 * v.0).atan2(u.0 * v.0 + u.1 * v.1)
    }

    /// Active constraints with their IDs.
    pub fn constraints(&self) -> impl Iterator<Item = (ConstraintId, &Constraint)> {
        self.constraints
            .iter()
            .enumerate()
            .filter_map(|(i, c)| c.as_ref().map(|c| (ConstraintId(i), c)))
    }

    fn equations(&self, x: &[f64], c: &Constraint, out: &mut Vec<f64>) {
        let p = |id: PointId| {
            let [i, j] = self.points[id.0];
            (x[i], x[j])
        };
        let radius = |id: CircleId| x[self.circles[id.0].1];
        let center = |id: CircleId| p(self.circles[id.0].0);
        let dir = |s: Seg| {
            let (a, b) = (p(s.0), p(s.1));
            (b.0 - a.0, b.1 - a.1)
        };
        let len = |v: (f64, f64)| v.0.hypot(v.1);
        let cross = |u: (f64, f64), v: (f64, f64)| u.0 * v.1 - u.1 * v.0;
        let dotp = |u: (f64, f64), v: (f64, f64)| u.0 * v.0 + u.1 * v.1;
        const EPS: f64 = 1e-12;
        match *c {
            Constraint::Fix(q, a, b) => {
                let (qx, qy) = p(q);
                out.extend([qx - a, qy - b]);
            }
            Constraint::Coincident(a, b) => {
                let (a, b) = (p(a), p(b));
                out.extend([a.0 - b.0, a.1 - b.1]);
            }
            Constraint::Horizontal(s) => out.push(dir(s).1),
            Constraint::Vertical(s) => out.push(dir(s).0),
            Constraint::Parallel(s, t) => {
                let (u, v) = (dir(s), dir(t));
                out.push(cross(u, v) / (len(u) * len(v) + EPS));
            }
            Constraint::Perpendicular(s, t) => {
                let (u, v) = (dir(s), dir(t));
                out.push(dotp(u, v) / (len(u) * len(v) + EPS));
            }
            Constraint::EqualLength(s, t) => out.push(len(dir(s)) - len(dir(t))),
            Constraint::Distance(a, b, d) => {
                let (a, b) = (p(a), p(b));
                out.push(len((b.0 - a.0, b.1 - a.1)) - d);
            }
            Constraint::Angle(s, t, theta) => {
                let (u, v) = (dir(s), dir(t));
                out.push(wrap_angle(cross(u, v).atan2(dotp(u, v)) - theta));
            }
            Constraint::OnLine(q, s) => {
                let (a, q) = (p(s.0), p(q));
                let u = dir(s);
                out.push(cross(u, (q.0 - a.0, q.1 - a.1)) / (len(u) + EPS));
            }
            Constraint::OnCircle(q, c) => {
                let (q, o) = (p(q), center(c));
                out.push(len((q.0 - o.0, q.1 - o.1)) - radius(c));
            }
            Constraint::Radius(c, r) => out.push(radius(c) - r),
            Constraint::Midpoint(m, s) => {
                let (m, a, b) = (p(m), p(s.0), p(s.1));
                out.extend([m.0 - (a.0 + b.0) / 2.0, m.1 - (a.1 + b.1) / 2.0]);
            }
            Constraint::Tangent(s, c) => {
                let (a, o) = (p(s.0), center(c));
                let u = dir(s);
                let d = cross(u, (o.0 - a.0, o.1 - a.1)) / (len(u) + EPS);
                let r = radius(c);
                out.push(d * d - r * r);
            }
            Constraint::Concentric(c1, c2) => {
                let (a, b) = (center(c1), center(c2));
                out.extend([a.0 - b.0, a.1 - b.1]);
            }
            Constraint::EqualRadius(c1, c2) => out.push(radius(c1) - radius(c2)),
        }
    }

    /// Residuals for all active constraints, with the owning constraint of each equation.
    fn residuals(&self, x: &[f64]) -> (Vec<f64>, Vec<ConstraintId>) {
        let (mut r, mut owners) = (Vec::new(), Vec::new());
        for (id, c) in self.constraints() {
            let before = r.len();
            self.equations(x, c, &mut r);
            owners.extend(std::iter::repeat_n(id, r.len() - before));
        }
        (r, owners)
    }

    /// Parameter indices a constraint depends on (2–6 per constraint).
    fn params_of(&self, c: &Constraint) -> Vec<usize> {
        let pt = |p: PointId| self.points[p.0];
        let circ = |c: CircleId| {
            let (center, r) = self.circles[c.0];
            let [x, y] = pt(center);
            [x, y, r]
        };
        let seg = |s: Seg| {
            let ([a, b], [c, d]) = (pt(s.0), pt(s.1));
            [a, b, c, d]
        };
        let mut v: Vec<usize> = match *c {
            Constraint::Fix(p, ..) => pt(p).to_vec(),
            Constraint::Coincident(p, q) | Constraint::Distance(p, q, _) => [pt(p), pt(q)].concat(),
            Constraint::Horizontal(s) | Constraint::Vertical(s) => seg(s).to_vec(),
            Constraint::Parallel(s, t)
            | Constraint::Perpendicular(s, t)
            | Constraint::EqualLength(s, t)
            | Constraint::Angle(s, t, _) => [seg(s), seg(t)].concat(),
            Constraint::OnLine(p, s) | Constraint::Midpoint(p, s) => {
                [pt(p).as_slice(), &seg(s)].concat()
            }
            Constraint::OnCircle(p, c) => [pt(p).as_slice(), &circ(c)].concat(),
            Constraint::Radius(c, _) => circ(c).to_vec(),
            Constraint::Tangent(s, c) => [seg(s).as_slice(), &circ(c)].concat(),
            Constraint::Concentric(a, b) | Constraint::EqualRadius(a, b) => {
                [circ(a), circ(b)].concat()
            }
        };
        v.sort_unstable();
        v.dedup();
        v
    }

    /// Jacobian by central differences (rows = equations, columns = parameters).
    /// Each constraint is differenced only over its own 2–6 parameters (the Jacobian is
    /// sparse), which keeps dragging within the per-frame budget.
    fn jacobian(&self, x: &[f64]) -> Vec<Vec<f64>> {
        let n = x.len();
        let mut j: Vec<Vec<f64>> = Vec::new();
        let mut xp = x.to_vec();
        let (mut rp, mut rm) = (Vec::new(), Vec::new());
        for (_, c) in self.constraints() {
            let first = j.len();
            rp.clear();
            self.equations(x, c, &mut rp);
            j.extend((0..rp.len()).map(|_| vec![0.0; n]));
            for col in self.params_of(c) {
                let h = 1e-7 * x[col].abs().max(1.0);
                xp[col] = x[col] + h;
                rp.clear();
                self.equations(&xp, c, &mut rp);
                xp[col] = x[col] - h;
                rm.clear();
                self.equations(&xp, c, &mut rm);
                xp[col] = x[col];
                for (k, (a, b)) in rp.iter().zip(&rm).enumerate() {
                    j[first + k][col] = (a - b) / (2.0 * h);
                }
            }
        }
        j
    }

    /// Damped Gauss–Newton (Levenberg) from `start`, in the **minimum-norm** form
    /// `δ = −Jᵀ (J Jᵀ + λ s I)⁻¹ r`. Each step is the smallest parameter change that reduces
    /// the residual, which is the "move as little as possible" behavior CAD dragging needs,
    /// and it stays well-conditioned when the sketch is under-constrained.
    /// Returns (solution, iterations, residual, converged).
    fn lm(&self, start: &[f64]) -> (Vec<f64>, usize, f64, bool) {
        let mut x = start.to_vec();
        let scale = 1.0 + x.iter().fold(0.0f64, |m, v| m.max(v.abs()));
        let tol = 1e-10 * scale;
        let mut r = self.residuals(&x).0;
        let mut cost = norm2(&r);
        let mut lambda = 1e-6;
        for it in 0..MAX_ITERS {
            if cost.sqrt() <= tol {
                return (x, it, cost.sqrt(), true);
            }
            let j = self.jacobian(&x);
            let m = j.len();
            // M = J Jᵀ (m × m).
            let mut jjt = vec![vec![0.0; m]; m];
            for a in 0..m {
                for b in a..m {
                    let v: f64 = j[a].iter().zip(&j[b]).map(|(p, q)| p * q).sum();
                    jjt[a][b] = v;
                    jjt[b][a] = v;
                }
            }
            let s = (0..m).fold(1e-12f64, |acc, k| acc.max(jjt[k][k]));
            let mut improved = false;
            while lambda < 1e10 {
                let mut damped = jjt.clone();
                for (k, row) in damped.iter_mut().enumerate() {
                    row[k] += lambda * s;
                }
                if let Some(y) = linalg::solve(damped, r.clone()) {
                    let mut xn = x.clone();
                    for (row, yi) in j.iter().zip(&y) {
                        for (xk, jk) in xn.iter_mut().zip(row) {
                            *xk -= jk * yi;
                        }
                    }
                    let rn = self.residuals(&xn).0;
                    let cn = norm2(&rn);
                    if cn < cost {
                        (x, r, cost) = (xn, rn, cn);
                        lambda = (lambda / 10.0).max(1e-15);
                        improved = true;
                        break;
                    }
                }
                lambda *= 10.0;
            }
            if !improved {
                return (x, it, cost.sqrt(), cost.sqrt() <= tol);
            }
        }
        let res = cost.sqrt();
        (x, MAX_ITERS, res, res <= tol)
    }

    /// Degrees-of-freedom analysis at the current parameters.
    pub fn analyze(&self) -> Status {
        let j = self.jacobian(&self.params);
        let owners = self.residuals(&self.params).1;
        let independent = linalg::independent_rows(&j, 1e-7);
        let rank = independent.iter().filter(|b| **b).count();
        let dof = self.params.len() - rank;
        let mut redundant: Vec<ConstraintId> = independent
            .iter()
            .zip(&owners)
            .filter(|(ok, _)| !**ok)
            .map(|(_, id)| *id)
            .collect();
        redundant.dedup();
        match (redundant.is_empty(), dof) {
            (false, _) => Status::Redundant {
                constraints: redundant,
                dof,
            },
            (true, 0) => Status::Full,
            (true, dof) => Status::Under { dof },
        }
    }

    /// Whether a point is fully determined by the constraints (drawn in normal ink in the UI).
    pub fn point_determined(&self, p: PointId) -> bool {
        let j = self.jacobian(&self.params);
        let max = j.iter().flatten().fold(1.0f64, |m, v| m.max(v.abs()));
        let det = linalg::determined_columns(&j, self.params.len(), 1e-8 * max);
        let [i, k] = self.points[p.0];
        det[i] && det[k]
    }

    /// Solves from the current state. On failure the sketch is left unchanged.
    pub fn solve(&mut self) -> Report {
        let (x, iterations, residual, ok) = self.lm(&self.params);
        if ok {
            self.params = x;
            return Report {
                status: self.analyze(),
                iterations,
                residual,
            };
        }
        // Find constraints whose removal alone makes the sketch solvable.
        let involved: Vec<ConstraintId> = self
            .constraints()
            .map(|(id, _)| id)
            .filter(|id| {
                let mut trial = self.clone();
                trial.constraints[id.0] = None;
                trial.lm(&self.params).3
            })
            .collect();
        Report {
            status: if involved.is_empty() {
                Status::NoConverge
            } else {
                Status::Conflict {
                    constraints: involved,
                }
            },
            iterations,
            residual,
        }
    }

    /// Adds a constraint and solves. A constraint that makes the sketch unsolvable is
    /// rejected and the sketch is left unchanged (SPEC-011 §2.4: conflicting edits are refused).
    pub fn add(&mut self, c: Constraint) -> Result<ConstraintId, Report> {
        self.constraints.push(Some(c));
        let id = ConstraintId(self.constraints.len() - 1);
        let report = self.solve();
        if report.solved() {
            Ok(id)
        } else {
            self.constraints.pop();
            Err(report)
        }
    }

    /// Removes a constraint (the sketch keeps its current shape).
    pub fn remove(&mut self, id: ConstraintId) {
        if let Some(slot) = self.constraints.get_mut(id.0) {
            *slot = None;
        }
    }

    /// Changes a dimension's value (e.g. when the notebook variable it follows changes).
    /// Rejected and rolled back if the sketch becomes unsolvable.
    pub fn set_value(&mut self, id: ConstraintId, value: f64) -> Result<Report, Report> {
        let Some(Some(old)) = self.constraints.get(id.0).cloned() else {
            return Err(Report {
                status: Status::NoConverge,
                iterations: 0,
                residual: f64::NAN,
            });
        };
        let Some(new) = old.with_value(value) else {
            return Err(Report {
                status: Status::NoConverge,
                iterations: 0,
                residual: f64::NAN,
            });
        };
        let saved = self.params.clone();
        self.constraints[id.0] = Some(new);
        let report = self.solve();
        if report.solved() {
            Ok(report)
        } else {
            self.constraints[id.0] = Some(old);
            self.params = saved;
            Err(report)
        }
    }

    /// Drags a point toward `(x, y)`: the point starts at the target and the solver restores
    /// the constraints, moving as little as possible. Fully constrained points don't move.
    pub fn drag(&mut self, p: PointId, x: f64, y: f64) -> Report {
        let saved = self.params.clone();
        let [i, j] = self.points[p.0];
        self.params[i] = x;
        self.params[j] = y;
        let report = self.solve();
        if !report.solved() {
            self.params = saved;
        }
        report
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-8
    }

    fn near(p: (f64, f64), q: (f64, f64)) -> bool {
        close(p.0, q.0) && close(p.1, q.1)
    }

    /// SPEC-011 G13: a fully constrained 8 × 5 rectangle.
    fn rectangle() -> (Sketch, [PointId; 4]) {
        let mut s = Sketch::new();
        let a = s.point(0.1, -0.2);
        let b = s.point(7.5, 0.4);
        let c = s.point(8.3, 5.2);
        let d = s.point(-0.3, 4.6);
        for c in [
            Constraint::Fix(a, 0.0, 0.0),
            Constraint::Horizontal(Seg(a, b)),
            Constraint::Horizontal(Seg(d, c)),
            Constraint::Vertical(Seg(a, d)),
            Constraint::Vertical(Seg(b, c)),
            Constraint::Distance(a, b, 8.0),
            Constraint::Distance(a, d, 5.0),
        ] {
            s.add(c).unwrap();
        }
        (s, [a, b, c, d])
    }

    #[test]
    fn rectangle_is_fully_constrained() {
        let (s, [a, b, c, d]) = rectangle();
        assert_eq!(s.analyze(), Status::Full);
        assert!(near(s.position(a), (0.0, 0.0)));
        assert!(near(s.position(b), (8.0, 0.0)));
        assert!(near(s.position(c), (8.0, 5.0)));
        assert!(near(s.position(d), (0.0, 5.0)));
        assert!(s.point_determined(c));
    }

    /// G14: a consistent extra constraint is reported as redundant, by ID.
    #[test]
    fn redundant_constraint_is_named() {
        let (mut s, [a, b, c, d]) = rectangle();
        let extra = s.add(Constraint::Parallel(Seg(a, b), Seg(d, c))).unwrap();
        match s.analyze() {
            Status::Redundant { constraints, dof } => {
                assert_eq!(dof, 0);
                assert!(constraints.contains(&extra), "{constraints:?}");
            }
            other => panic!("expected redundant, got {other:?}"),
        }
    }

    /// G15: contradicting dimensions are rejected and the sketch is unchanged.
    #[test]
    fn conflicting_dimension_is_rejected() {
        let (mut s, [a, b, ..]) = rectangle();
        let before = s.position(b);
        let err = s.add(Constraint::Distance(a, b, 2.0)).unwrap_err();
        match err.status {
            Status::Conflict { constraints } => assert!(!constraints.is_empty()),
            other => panic!("expected conflict, got {other:?}"),
        }
        assert!(near(s.position(b), before));
        assert_eq!(s.constraints().count(), 7);
    }

    /// G16: dragging keeps constraints; only free degrees of freedom move.
    #[test]
    fn drag_respects_constraints() {
        let mut s = Sketch::new();
        let a = s.point(0.0, 0.0);
        let b = s.point(4.0, 0.0);
        let c = s.point(1.0, 3.0);
        s.add(Constraint::Fix(a, 0.0, 0.0)).unwrap();
        s.add(Constraint::Distance(a, b, 4.0)).unwrap();
        assert_eq!(s.analyze(), Status::Under { dof: 3 }); // b's angle + c's two coordinates
        s.drag(b, 10.0, 10.0);
        let h = std::f64::consts::FRAC_1_SQRT_2 * 4.0;
        assert!(near(s.position(b), (h, h)), "{:?}", s.position(b));
        assert!(near(s.position(c), (1.0, 3.0)));
        // A fixed point does not move when dragged.
        s.drag(a, 5.0, 5.0);
        assert!(near(s.position(a), (0.0, 0.0)));
        assert!(s.point_determined(a) && !s.point_determined(c));
    }

    /// G17 (solver side): changing a dimension value re-solves; dependents follow.
    #[test]
    fn changing_a_dimension_resolves_dependents() {
        let mut s = Sketch::new();
        let a = s.point(0.0, 0.0);
        let b = s.point(3.0, 0.1);
        let m = s.point(1.0, 1.0);
        s.add(Constraint::Fix(a, 0.0, 0.0)).unwrap();
        s.add(Constraint::Horizontal(Seg(a, b))).unwrap();
        let len = s.add(Constraint::Distance(a, b, 4.0)).unwrap();
        s.add(Constraint::Midpoint(m, Seg(a, b))).unwrap();
        assert_eq!(s.analyze(), Status::Full);
        assert!(near(s.position(m), (2.0, 0.0)));
        s.set_value(len, 10.0).unwrap();
        assert!(near(s.position(m), (5.0, 0.0)));
        assert!(s.set_value(len, 10.0).is_ok());
    }

    #[test]
    fn three_four_five_triangle_has_a_right_angle() {
        let mut s = Sketch::new();
        let a = s.point(0.0, 0.0);
        let b = s.point(4.2, 0.3);
        let c = s.point(3.8, 2.9);
        s.add(Constraint::Fix(a, 0.0, 0.0)).unwrap();
        s.add(Constraint::Horizontal(Seg(a, b))).unwrap();
        s.add(Constraint::Distance(a, b, 4.0)).unwrap();
        s.add(Constraint::Distance(b, c, 3.0)).unwrap();
        s.add(Constraint::Distance(a, c, 5.0)).unwrap();
        assert_eq!(s.analyze(), Status::Full);
        let angle = s.angle(Seg(b, a), Seg(b, c)).abs();
        assert!(close(angle, PI / 2.0), "{angle}");
    }

    #[test]
    fn angle_dimension_makes_equilateral_triangle() {
        let mut s = Sketch::new();
        let a = s.point(0.0, 0.0);
        let b = s.point(5.0, 0.0);
        let c = s.point(2.0, 3.0);
        s.add(Constraint::Fix(a, 0.0, 0.0)).unwrap();
        s.add(Constraint::Horizontal(Seg(a, b))).unwrap();
        s.add(Constraint::Distance(a, b, 6.0)).unwrap();
        s.add(Constraint::EqualLength(Seg(a, b), Seg(a, c)))
            .unwrap();
        s.add(Constraint::angle_deg(Seg(a, b), Seg(a, c), 60.0))
            .unwrap();
        assert_eq!(s.analyze(), Status::Full);
        assert!(close(s.length(Seg(b, c)), 6.0));
    }

    #[test]
    fn tangent_line_touches_circle() {
        let mut s = Sketch::new();
        let o = s.point(0.0, 0.0);
        let circle = s.circle(o, 1.5);
        let p = s.point(-5.0, 2.5);
        let q = s.point(5.0, 2.6);
        s.add(Constraint::Fix(o, 0.0, 0.0)).unwrap();
        s.add(Constraint::Radius(circle, 2.0)).unwrap();
        s.add(Constraint::Horizontal(Seg(p, q))).unwrap();
        s.add(Constraint::Tangent(Seg(p, q), circle)).unwrap();
        assert!(close(s.position(p).1.abs(), 2.0), "{:?}", s.position(p));
        let r = s.point(1.0, 1.0);
        s.add(Constraint::OnCircle(r, circle)).unwrap();
        let rp = s.position(r);
        assert!(close(rp.0.hypot(rp.1), 2.0));
    }

    #[test]
    fn perpendicular_and_parallel() {
        let mut s = Sketch::new();
        let a = s.point(0.0, 0.0);
        let b = s.point(3.0, 1.0);
        let c = s.point(1.0, 2.0);
        let d = s.point(2.0, 5.0);
        s.add(Constraint::Perpendicular(Seg(a, b), Seg(c, d)))
            .unwrap();
        assert!(close(s.angle(Seg(a, b), Seg(c, d)).abs(), PI / 2.0));
        let e = s.point(0.0, 1.0);
        let f = s.point(3.0, 2.5);
        s.add(Constraint::Parallel(Seg(a, b), Seg(e, f))).unwrap();
        assert!(close(s.angle(Seg(a, b), Seg(e, f)).sin(), 0.0));
    }

    /// A 30-segment chain with lengths and angles solves (performance smoke test).
    #[test]
    fn larger_sketch_converges() {
        let mut s = Sketch::new();
        let mut pts = vec![s.point(0.0, 0.0)];
        s.add(Constraint::Fix(pts[0], 0.0, 0.0)).unwrap();
        for i in 1..=30 {
            let p = s.point(i as f64 * 1.1, (i as f64 * 0.7).sin());
            pts.push(p);
            s.add(Constraint::Distance(pts[i - 1], p, 1.0))
                .unwrap_or_else(|e| panic!("segment {i}: {e:?}"));
        }
        s.add(Constraint::Horizontal(Seg(pts[0], pts[1]))).unwrap();
        let start = std::time::Instant::now();
        let report = s.solve();
        assert!(report.solved());
        assert_eq!(s.analyze(), Status::Under { dof: 29 });
        for w in pts.windows(2) {
            assert!(close(s.length(Seg(w[0], w[1])), 1.0));
        }
        eprintln!("30-segment re-solve: {:?}", start.elapsed());
    }
}
