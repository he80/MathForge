use crate::normalize::normalize_char;
use crate::splice::{RowPath, Selector};
use crate::{Atom, Row, Template};

/// Non-letter, non-digit characters allowed as atoms (SPEC-001 §4.2).
const ALLOWED_SYMBOLS: &[char] = &[
    '.', 'π', '∞', 'ⅇ', 'ⅈ', '+', '−', '±', '∓', '·', '×', '/', '÷', '!', '%', '′', '°', '∂', '∇',
    '=', '≔', '≡', '→', '⩵', '<', '>', '≤', '≥', '≠', '≈', ',', ';', '‥', '\u{2062}',
    // Geometry (SPEC-011 §4.2).
    '∠', '△', '≅', '≇', '∼', '⊥', '∥', '∦', '⊙',
];

/// True if `c` may appear as a character atom (after normalization).
pub fn is_allowed_char(c: char) -> bool {
    c.is_alphabetic() || c.is_ascii_digit() || ALLOWED_SYMBOLS.contains(&c)
}

/// What invariant was broken.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ViolationKind {
    /// Character outside the allowed atom set.
    DisallowedChar(char),
    /// Character that normalization would change (e.g. ASCII `-`).
    NotNormalized(char),
    /// `sup`, `sub` or `idx` as the first atom of a Row (§4.3 rule 1).
    ScriptAtRowStart,
    /// Literal `sub` not directly after a letter or accent (§4.3 rule 2).
    LiteralSubMisplaced,
    /// `unit` nested inside `unit` (§4.3 rule 3).
    NestedUnit,
    /// Empty or ragged matrix (§4.3 rule 4).
    BadMatrix,
}

/// One invariant violation, located by the Row path and atom index.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Violation {
    /// Row containing the offending atom.
    pub path: RowPath,
    /// Atom index within that Row.
    pub index: usize,
    /// The violated rule.
    pub kind: ViolationKind,
}

/// Checks the SPEC-001 §4.3 invariants. Returns every violation found (empty = valid).
pub fn validate(root: &Row) -> Vec<Violation> {
    let mut out = Vec::new();
    walk(root, &mut RowPath::root(), false, &mut out);
    out
}

fn walk(row: &Row, path: &mut RowPath, in_unit: bool, out: &mut Vec<Violation>) {
    let mut push = |index, kind| {
        out.push(Violation {
            path: path.clone(),
            index,
            kind,
        })
    };
    for (i, atom) in row.iter().enumerate() {
        match atom {
            Atom::Char(c) => {
                if normalize_char(*c) != *c {
                    push(i, ViolationKind::NotNormalized(*c));
                } else if !is_allowed_char(*c) {
                    push(i, ViolationKind::DisallowedChar(*c));
                }
            }
            Atom::Template(t) => {
                if i == 0
                    && matches!(
                        **t,
                        Template::Sup { .. } | Template::Sub { .. } | Template::Idx { .. }
                    )
                {
                    push(i, ViolationKind::ScriptAtRowStart);
                }
                if matches!(**t, Template::Sub { .. }) && i > 0 {
                    let ok = match &row[i - 1] {
                        Atom::Char(c) => c.is_alphabetic(),
                        Atom::Template(p) => matches!(**p, Template::Accent { .. }),
                    };
                    if !ok {
                        push(i, ViolationKind::LiteralSubMisplaced);
                    }
                }
                if in_unit && matches!(**t, Template::Unit { .. }) {
                    push(i, ViolationKind::NestedUnit);
                }
                if let Template::Mat { r, .. } = &**t {
                    let width = r.first().map_or(0, Vec::len);
                    if width == 0 || r.iter().any(|cells| cells.len() != width) {
                        push(i, ViolationKind::BadMatrix);
                    }
                }
            }
        }
    }
    for (i, atom) in row.iter().enumerate() {
        let Atom::Template(t) = atom else { continue };
        let child_in_unit = in_unit || matches!(**t, Template::Unit { .. });
        if let Template::Mat { r, .. } = &**t {
            for (ri, cells) in r.iter().enumerate() {
                for (ci, cell) in cells.iter().enumerate() {
                    path.push(i, Selector::Cell(ri, ci));
                    walk(cell, path, child_in_unit, out);
                    path.pop();
                }
            }
        } else {
            for (name, slot) in t.slots() {
                path.push(i, Selector::Slot(name.to_string()));
                walk(slot, path, child_in_unit, out);
                path.pop();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json::row_from_json;
    use serde_json::json;

    fn kinds(v: serde_json::Value) -> Vec<ViolationKind> {
        validate(&row_from_json(&v).unwrap())
            .into_iter()
            .map(|v| v.kind)
            .collect()
    }

    #[test]
    fn valid_trees_pass() {
        assert!(
            kinds(json!(["σ", {"k":"sub","lit":true,"s":["y"]}, "≔250", {"k":"unit","u":["MPa"]}]))
                .is_empty()
        );
        assert!(kinds(json!(["x", {"k":"sup","e":["2"]}, "+1"])).is_empty());
    }

    #[test]
    fn detects_each_rule() {
        assert_eq!(
            kinds(json!([{"k":"sup","e":["2"]}])),
            vec![ViolationKind::ScriptAtRowStart]
        );
        assert_eq!(
            kinds(json!(["2", {"k":"sub","s":["x"]}])),
            vec![ViolationKind::LiteralSubMisplaced]
        );
        assert_eq!(
            kinds(json!([{"k":"unit","u":[{"k":"unit","u":["m"]}]}])),
            vec![ViolationKind::NestedUnit]
        );
        assert_eq!(
            kinds(json!([{"k":"mat","r":[[["1"],["2"]],[["3"]]]}])),
            vec![ViolationKind::BadMatrix]
        );
        assert_eq!(
            kinds(json!([{"k":"mat","r":[]}])),
            vec![ViolationKind::BadMatrix]
        );
        assert_eq!(
            kinds(json!(["a-b"])),
            vec![ViolationKind::NotNormalized('-')]
        );
        assert_eq!(
            kinds(json!(["a&b"])),
            vec![ViolationKind::DisallowedChar('&')]
        );
    }

    #[test]
    fn reports_nested_paths() {
        let v =
            validate(&row_from_json(&json!(["x+", {"k":"frac","n":["1"],"d":["a&"]}])).unwrap());
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].path.to_json(), json!([2, "d"]));
        assert_eq!(v[0].index, 1);
    }
}
