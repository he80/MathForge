//! Prints the unit database as JSON lines, for external cross-checks
//! (`tools/pint_crosscheck.py`):
//!
//! ```sh
//! cargo run -q -p lemma-units --example dump_units > units.jsonl
//! ```

use lemma_units::{Shift, db};

fn json_str(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn main() {
    for u in db().units() {
        let dims: Vec<String> = u.dim.exps().iter().map(|e| e.to_string()).collect();
        let shift = match &u.shift {
            Shift::None => "null".to_string(),
            Shift::Fixed(n) => format!("{:e}", n.to_f64()),
            Shift::Gauge => json_str("gauge"),
        };
        println!(
            "{{\"symbol\":{},\"name\":{},\"scale\":{:e},\"exact\":{},\"shift\":{},\"dim\":[{}]}}",
            json_str(&u.symbol),
            json_str(&u.name),
            u.scale.to_f64(),
            u.scale.is_exact(),
            shift,
            dims.iter()
                .map(|d| json_str(d))
                .collect::<Vec<_>>()
                .join(",")
        );
    }
}
