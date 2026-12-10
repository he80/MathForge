//! Diagnostic severities and explanations (SPEC-001 §6.8, §7.8; BLUEPRINT §2.4).
//!
//! A code's prefix gives its standard severity (`E-` error, `W-` warning, `I-` note). Engineer
//! mode is stricter: some warnings become errors (the value is withheld) and some notes become
//! warnings. The code itself never changes, so a code always leads to the same explanation.

use crate::eval::Mode;

/// How serious a diagnostic is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    /// A note: the result is right, read as stated.
    Info,
    /// The result is shown but may not be what was meant.
    Warning,
    /// No result.
    Error,
}

impl Severity {
    /// `"error"`, `"warning"` or `"info"`.
    pub fn as_str(self) -> &'static str {
        match self {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Info => "info",
        }
    }
}

/// Warnings that are errors in Engineer mode (§7.8): the value is withheld.
pub const ENGINEER_ERRORS: &[&str] = &[
    "W-AFFINE-SCALE",
    "W-ANGLE-HZ",
    "W-AMBIGUOUS-SLASH",
    "W-UNIT-DEPRECATED",
    "W-SOLVE-DEFAULT-GUESS",
];

/// Notes that are warnings in Engineer mode (§7.8).
pub const ENGINEER_WARNINGS: &[&str] = &["I-ANGLE-RAD-ASSUMED", "I-UNIT-VARIANT"];

/// The severity of a code in a mode.
pub fn severity(code: &str, mode: Mode) -> Severity {
    if mode == Mode::Engineer {
        if ENGINEER_ERRORS.contains(&code) {
            return Severity::Error;
        }
        if ENGINEER_WARNINGS.contains(&code) {
            return Severity::Warning;
        }
    }
    if code.starts_with("I-") {
        Severity::Info
    } else if code.starts_with("W-") {
        Severity::Warning
    } else {
        Severity::Error
    }
}

/// Every code with what it means and what to do, for Student-mode messages and Help.
pub const CATALOG: &[(&str, &str)] = &[
    (
        "E-SOLVE-NONLINEAR",
        "An equation in a name that is not defined is solved on its line when it is linear or quadratic in it (not 1/x, x³ or sin x). Use a solve block (`solve x:`) or root(…) for the others.",
    ),
    (
        "E-EQ-NO-REAL-SOLUTION",
        "A quadratic a·x² + b·x + c = 0 has no real solution when b² − 4ac is negative: its graph does not cross zero. Check the signs in the equation.",
    ),
    (
        "E-EQ-NO-SOLUTION",
        "The unknown's terms cancel and the numbers left over are not equal, so no value makes the equation true. Check the equation.",
    ),
    (
        "I-EQ-ALWAYS-TRUE",
        "The unknown's terms cancel and so do the numbers: the equation is true for every value, so there is nothing to solve.",
    ),
    (
        "E-PARSE",
        "The line could not be read as math. Look for a missing operator, bracket or argument.",
    ),
    (
        "E-PARSE-ARGS",
        "A function got the wrong number or kind of arguments. Help lists what each function takes.",
    ),
    (
        "E-PARSE-EMPTY-SLOT",
        "A box of a fraction, power, root or subscript is still empty. Fill it in.",
    ),
    (
        "E-PARSE-TRAILING-OP",
        "The line ends with an operator. Finish the expression or delete the operator.",
    ),
    (
        "E-PARSE-NESTED-ASSIGN",
        "A line defines one thing: `=`, `:=` and `≡` can be used once, at the top level.",
    ),
    (
        "E-PARSE-UNSUPPORTED",
        "This notation is understood but cannot be evaluated yet.",
    ),
    (
        "E-PARSE-EQUATION",
        "A step starting with ⇔ is one equation with one `=`.",
    ),
    (
        "E-UNDEFINED",
        "The name has no value here. Define it above the line that uses it: a sheet is read from top to bottom.",
    ),
    (
        "E-UPSTREAM",
        "A value this line uses has an error. Fix that line and this one updates.",
    ),
    (
        "E-DOMAIN",
        "The math is undefined for these values, such as the root of a negative number or a division by zero.",
    ),
    ("E-DIM", "The units do not fit together in this operation."),
    (
        "E-DIM-ADD",
        "Only quantities of the same kind add or subtract: a length and a length, not a length and a force. Check the units of each term.",
    ),
    (
        "E-DIM-COMPARE",
        "Only quantities of the same kind can be compared.",
    ),
    (
        "E-DIM-FN-ARG",
        "sin, ln, exp and similar functions take a plain number (sin and cos also take an angle). Divide by a unit to make the argument a plain number.",
    ),
    (
        "E-DIM-POW-EXP",
        "An exponent is a plain number. Divide by a unit to make it one.",
    ),
    (
        "E-DIM-POW-VAR",
        "A quantity with a unit can only be raised to an exact power such as 2 or 1/2, not to a computed one.",
    ),
    (
        "E-DIM-EXP-RANGE",
        "A unit's power became too large to represent.",
    ),
    (
        "E-DIM-LIMITS",
        "The limits must be the same kind of quantity, and the same kind as the variable.",
    ),
    (
        "E-DIM-SOLVE-INCONSISTENT",
        "The equations need different units for the same unknown. Check the units of each equation.",
    ),
    (
        "E-RESULT-UNIT-MISMATCH",
        "The chosen result unit measures another kind of quantity than the result. Pick a unit from the menu.",
    ),
    (
        "E-UNIT-OR-NAME",
        "MathForge does not guess between a unit and a name defined above with the same symbol: brackets say which you mean.",
    ),
    (
        "E-UNIT-UNKNOWN",
        "The unit is not in the unit library. Check the spelling, or pick it from the units palette.",
    ),
    (
        "E-UNIT-AMBIG",
        "The symbol means more than one unit (US or UK gallon, for example). Write the one you mean.",
    ),
    (
        "E-AFFINE-ADD",
        "Two readings on an offset scale (°C, °F, gauge pressure) cannot be added. Add a difference (Δ°C) or use kelvin.",
    ),
    (
        "E-SOLVE-NO-CONVERGE",
        "The solver found no solution. Give another guess (`x ← …`) or a range in which the sides cross.",
    ),
    (
        "E-SOLVE-COUNT",
        "A solve block needs at least as many equations as unknowns.",
    ),
    (
        "E-SOLVE-DEPENDENT",
        "`2x + 2y = 6` is `x + y = 3` twice, so it adds nothing. Add an equation that says something new.",
    ),
    (
        "E-SOLVE-INCONSISTENT",
        "The unknowns appear in the same proportions but the numbers differ, as in `x + y = 3` and `x + y = 4`. Check the equations.",
    ),
    (
        "I-SYMBOLIC",
        "A line ending in `->` asks for a symbolic result: `expand((x + 1)²) ->`, `factor(…)`, `simplify(…)`, `diff(w(x), x) ->`, `integrate(…, x)`, `solve(x² = 4, x)`. The engine itself has no symbolic algebra: the lemma command line, the MCP server and exports answer it with SymPy (Python), and check the answer numerically. Exam mode answers none.",
    ),
    (
        "W-SYMBOLIC",
        "The symbolic line has no result: the reason is in the message. Common ones: Python with SymPy is not installed (set LEMMA_PYTHON), the formula mixes kinds of quantity, or the answer failed the engine's numeric check and is not shown.",
    ),
    (
        "I-SOLVE-OTHER-ROOT",
        "The equation has two solutions and a solve block keeps one: the one its guess leads to. Give a guess near the other (`solve x ≈ 3:`) to get that one.",
    ),
    (
        "E-STEP-ALONE",
        "A step (`=`, `≈`, `⇔`) continues the line above it, so there must be one.",
    ),
    (
        "E-SETTINGS",
        "A notebook setting has a value the engine does not know.",
    ),
    (
        "E-PLOT-EXPR",
        "A plot draws expressions or functions, not definitions.",
    ),
    ("E-PLOT-VAR", "The plot variable is a name, such as x."),
    (
        "E-PLOT-RANGE",
        "The range is empty, or its ends are different kinds of quantity.",
    ),
    (
        "E-PLOT-LOG",
        "A log axis shows only values above zero. Start the range above zero.",
    ),
    (
        "E-PLOT-UNIT",
        "The axis unit measures another kind of quantity than the values.",
    ),
    (
        "E-PLOT-DIM-MISMATCH",
        "A plot has two axes, each for one kind of quantity. Plot the third kind separately.",
    ),
    (
        "W-AFFINE-SCALE",
        "A temperature on an offset scale (°C, °F) or a gauge pressure was multiplied or divided, so its absolute value (K, Pa) was used. Write kelvin, or Δ°C for a difference.",
    ),
    (
        "W-ANGLE-HZ",
        "Hertz counts cycles per second; an angular speed is in rad/s. Multiply by 2π to convert.",
    ),
    (
        "W-AMBIGUOUS-SLASH",
        "The unit has more than one `/`, so it could be read two ways. Use brackets or `·` to say which.",
    ),
    (
        "W-UNIT-DEPRECATED",
        "The unit is no longer recommended. Use the unit it names instead.",
    ),
    (
        "W-SOLVE-DEFAULT-GUESS",
        "There was no guess, so the solver started from 1 in SI units. Give a guess (`x ← 10 mm`) to be sure of the solution.",
    ),
    (
        "W-INTEGRAL-ACCURACY",
        "The integrand may jump or grow without limit, so the integral is uncertain. Split the range at the trouble point.",
    ),
    (
        "W-GAUGE-REF",
        "A gauge pressure is relative to the reference pressure set for the notebook.",
    ),
    (
        "W-PLOT-REF",
        "A limit line or marker is outside what the axis can show.",
    ),
    (
        "W-PLOT-VIEW",
        "The zoomed view could not be used; the full range is shown.",
    ),
    (
        "W-PLOT-EMPTY",
        "The function has no values to draw in this range.",
    ),
    (
        "W-PLOT-ALIASING",
        "The function changes faster than the plot can draw. Narrow the range.",
    ),
    (
        "I-ANGLE-RAD-ASSUMED",
        "sin, cos and tan read a plain number as radians. Write `30°` or `0.5 rad` to say which you mean.",
    ),
    (
        "I-UNIT-VARIANT",
        "The unit has regional variants (US and UK gallon, for example); the notebook's unit system chose one. Write the variant to be explicit.",
    ),
    (
        "I-AFFINE-AS-DELTA",
        "Inside a compound unit (J/(kg·°C)) a temperature unit means a difference, as written.",
    ),
];

/// What a code means and what to do about it.
pub fn explain(code: &str) -> Option<&'static str> {
    CATALOG.iter().find(|(c, _)| *c == code).map(|(_, t)| *t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engineer_mode_is_stricter() {
        assert_eq!(severity("W-AFFINE-SCALE", Mode::Student), Severity::Warning);
        assert_eq!(severity("W-AFFINE-SCALE", Mode::Engineer), Severity::Error);
        assert_eq!(
            severity("I-ANGLE-RAD-ASSUMED", Mode::Student),
            Severity::Info
        );
        assert_eq!(
            severity("I-ANGLE-RAD-ASSUMED", Mode::Engineer),
            Severity::Warning
        );
        assert_eq!(
            severity("I-UNIT-VARIANT", Mode::Engineer),
            Severity::Warning
        );
        assert_eq!(
            severity("I-AFFINE-AS-DELTA", Mode::Engineer),
            Severity::Info
        );
        assert_eq!(severity("E-DIM-ADD", Mode::Student), Severity::Error);
    }

    #[test]
    fn every_code_in_the_sources_is_explained() {
        // The codes the crates can raise: kept in step with the catalog by this test.
        let mut missing = Vec::new();
        let mut files = Vec::new();
        let mut dirs: Vec<std::path::PathBuf> = ["src", "../lemma-units/src", "../lemma-plot/src"]
            .iter()
            .map(|d| std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(d))
            .collect();
        while let Some(dir) = dirs.pop() {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    dirs.push(path);
                } else {
                    files.push(path);
                }
            }
        }
        {
            for path in files {
                let text = std::fs::read_to_string(path).unwrap();
                for part in text.split('"').skip(1).step_by(2) {
                    let code = part.len() > 2
                        && matches!(part.get(..2), Some("E-" | "W-" | "I-"))
                        && part[2..]
                            .chars()
                            .all(|c| c.is_ascii_uppercase() || c == '-');
                    if code && explain(part).is_none() && !missing.contains(&part.to_string()) {
                        missing.push(part.to_string());
                    }
                }
            }
        }
        assert!(
            missing.is_empty(),
            "codes without an explanation: {missing:?}"
        );
    }
}
