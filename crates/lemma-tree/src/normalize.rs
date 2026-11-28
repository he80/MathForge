use crate::{Atom, Row};

/// Maps a character to its canonical atom form (SPEC-001 §4.2).
///
/// ASCII hyphen → minus, apostrophe → prime, micro sign → Greek mu, ohm sign → Greek Omega,
/// Kelvin sign → `K`, `*` → middle dot. Full NFC composition happens at the API boundary.
pub fn normalize_char(c: char) -> char {
    match c {
        '-' => '−',
        '\'' => '′',
        '\u{00B5}' => 'μ',
        '\u{2126}' => 'Ω',
        '\u{212A}' => 'K',
        '*' => '·',
        other => other,
    }
}

/// Normalizes every character atom in a tree, in place.
pub fn normalize(row: &mut Row) {
    for atom in row.iter_mut() {
        match atom {
            Atom::Char(c) => *c = normalize_char(*c),
            Atom::Template(t) => {
                for r in t.rows_mut() {
                    normalize(r);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json::{row_from_json, row_to_json};
    use serde_json::json;

    #[test]
    fn normalizes_recursively() {
        let mut row =
            row_from_json(&json!(["a-b*c", {"k":"unit","u":["\u{00B5}m"]}, "f'"])).unwrap();
        normalize(&mut row);
        assert_eq!(
            row_to_json(&row),
            json!(["a−b·c", {"k":"unit","u":["μm"]}, "f′"])
        );
    }
}
