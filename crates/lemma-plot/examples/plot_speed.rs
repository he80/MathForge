//! Times sampling a plot (BLUEPRINT §2.5 "Sampling"): a trace evaluated 4,000 times by the
//! evaluator and in its compiled form, then whole plots. Run:
//! cargo run --release -p lemma-plot --example plot_speed
use lemma_core::{Settings, sheet_scope, units::Number};

fn main() {
    let settings = Settings::from_pairs(&[("mode".into(), "student".into())]).unwrap();
    let sheet = "P = 10 kN\nL = 2.5 m\nE = 200 GPa\nI = 8.33e6 mm^4\n\
        w(x) = P·x²·(3L − x)/(6·E·I)\nM(x) = P·(L − x)";
    let scope = sheet_scope(sheet, &settings);
    let e = scope.parse("w(x) + M(x)·x²/(2·E·I)").unwrap();
    let mut like = scope.scope.eval(&scope.parse("1 m").unwrap()).unwrap();
    let n = 4000;
    let xs: Vec<f64> = (0..n).map(|i| 2.5 * f64::from(i) / f64::from(n)).collect();
    let mut binder = scope.scope.binder("x");
    let t = std::time::Instant::now();
    let mut slow = 0.0;
    for &x in &xs {
        like.value = Number::Float(x);
        slow += binder.eval(&e, like.clone()).unwrap().value.to_f64();
    }
    let t_slow = t.elapsed().as_secs_f64() * 1000.0;
    let c = scope.scope.compile(&e, "x").expect("compiles");
    let t = std::time::Instant::now();
    let fast: f64 = xs.iter().map(|&x| c.eval(x).unwrap()).sum();
    let t_fast = t.elapsed().as_secs_f64() * 1000.0;
    assert_eq!(slow.to_bits(), fast.to_bits());
    println!("{n} samples: evaluator {t_slow:.2} ms, compiled {t_fast:.3} ms");
    let spec = lemma_plot::Spec {
        traces: vec!["w(x)".into(), "sin(x/(0.05 m))·w(x)".into()],
        var: "x".into(),
        from: "0".into(),
        to: "L".into(),
        ..Default::default()
    };
    let mut times = Vec::new();
    for _ in 0..20 {
        let t = std::time::Instant::now();
        let p = lemma_plot::plot(sheet, &settings, &spec).unwrap();
        times.push(t.elapsed().as_secs_f64() * 1000.0);
        assert!(!p.traces.is_empty());
    }
    times.sort_by(f64::total_cmp);
    println!("a plot of two traces: median {:.2} ms", times[10]);
}
