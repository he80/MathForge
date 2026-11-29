//! Frame-budget check (G-M1 target: ≤ 4 ms per drag solve at 100 constraints, release build).
//! Run: cargo test --release -p lemma-geometry --test drag_budget -- --nocapture

use lemma_geometry::{Constraint, Seg, Sketch};

#[test]
fn drag_solve_time_for_100_constraints() {
    let mut s = Sketch::new();
    let mut pts = vec![s.point(0.0, 0.0)];
    s.add(Constraint::Fix(pts[0], 0.0, 0.0)).unwrap();
    let mut constraints = 1;
    for i in 1..=66 {
        let p = s.point(i as f64 * 1.05, (i as f64 * 0.5).sin() * 0.3);
        s.add(Constraint::Distance(pts[i - 1], p, 1.0)).unwrap();
        constraints += 1;
        if i % 2 == 0 {
            s.add(Constraint::Horizontal(Seg(pts[i - 1], p))).unwrap();
            constraints += 1;
        }
        pts.push(p);
    }
    let last = *pts.last().unwrap();
    let mut worst = std::time::Duration::ZERO;
    for k in 0..20 {
        let t = std::time::Instant::now();
        let report = s.drag(last, 40.0, 5.0 + k as f64 * 0.1);
        worst = worst.max(t.elapsed());
        assert!(report.solved(), "{report:?}");
    }
    eprintln!(
        "{} constraints, {} unknowns: worst drag solve {:?}",
        constraints,
        pts.len() * 2,
        worst
    );
    assert_eq!(constraints, 100);
    // Timing only means something in optimized builds (a debug build is ~20× slower, which made
    // this flaky). Loose regression bound for CI machines; the 4 ms target is tracked in the
    // solver report and measured with `--release`.
    if !cfg!(debug_assertions) {
        assert!(
            worst < std::time::Duration::from_millis(25),
            "drag solve took {worst:?}"
        );
    }
}
