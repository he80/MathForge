//! Times a 500-line calculation sheet (BLUEPRINT §2.3 budget: a top input change → all
//! dependents in ≤ 100 ms p95), evaluated afresh and with the memo of the evaluation before
//! (SPEC-001 §7.3), for an edit of the top input (every line depends on it) and of an input
//! near the bottom (one line does); then a sheet of integrals and solve blocks. Run:
//! cargo run --release -p lemma-core --example sheet_speed
fn main() {
    let mut text = String::from("L = 2.5 m\nP = 10 kN\nE = 200 GPa\nI = 8.33e6 mm^4\n");
    for i in 0..124 {
        text.push_str(&format!(
            "a{i} = P·L^3/(3·E·I) + {i} mm\nb{i} = a{i}/L == mm/m\nc{i} = sqrt(a{i}·L) == mm\nd{i} = P·(L − a{i}) == kN·m\n"
        ));
    }
    text.push_str("Q = 1 kN\nR = Q·L == kN·m\n");
    let settings = lemma_core::Settings::from_pairs(&[("mode".into(), "student".into())]).unwrap();
    let time = |text: &str, what: &str, from: &str, to: &dyn Fn(f64) -> String, memo: bool| {
        let lines = text.lines().count();
        let mut m = lemma_core::Memo::default();
        lemma_core::evaluate_sheet_memo(text, &settings, &mut m);
        let mut times = Vec::new();
        for k in 0..20 {
            let edited = text.replacen(from, &to(f64::from(k + 1)), 1);
            let t = std::time::Instant::now();
            let out = if memo {
                lemma_core::evaluate_sheet_memo(&edited, &settings, &mut m)
            } else {
                lemma_core::evaluate_sheet(&edited, &settings)
            };
            times.push(t.elapsed().as_secs_f64() * 1000.0);
            assert!(out.iter().all(|l| !l.result.has_error()));
        }
        times.sort_by(f64::total_cmp);
        println!(
            "{lines} lines, {what}: median {:.1} ms, p95 {:.1} ms",
            times[10], times[18]
        );
    };
    let top = |x: f64| format!("L = {} m", 2.5 + x * 0.01);
    let bottom = |x: f64| format!("Q = {x} kN");
    time(&text, "afresh", "L = 2.5 m", &top, false);
    time(&text, "memo, top input edited", "L = 2.5 m", &top, true);
    time(
        &text,
        "memo, bottom input edited",
        "Q = 1 kN",
        &bottom,
        true,
    );
    // Heavier lines: integrals and solve blocks, then an input near the bottom.
    let mut heavy = String::from("L = 2.5 m\nk = 800 N/m\n");
    for i in 1..=40 {
        heavy.push_str(&format!(
            "A{i} = ∫_0^L sin(x/(1 m))·x dx ==\nsolve u{i} ≈ 1 m:\n  k·u{i}·(1 + u{i}/L) = {i} N\n"
        ));
    }
    heavy.push_str("Q = 1 kN\nR = Q·L == kN·m\n");
    time(&heavy, "heavy, afresh", "Q = 1 kN", &bottom, false);
    time(
        &heavy,
        "heavy, memo, bottom input edited",
        "Q = 1 kN",
        &bottom,
        true,
    );
}
