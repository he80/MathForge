use serde_json::{Value, json};

use crate::{Atom, Row, TreeError};

/// How to step from a template atom into one of its Rows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Selector {
    /// A named slot (`"n"`, `"d"`, `"e"`, …).
    Slot(String),
    /// A matrix cell `(row, col)`; JSON form `"r", row, col`.
    Cell(usize, usize),
}

/// A path from a region's root Row to a nested Row (SPEC-001 §9.1).
///
/// Each step is *(atom index of a template, selector into that template)*.
/// JSON form: `[3, "n"]`, or `[5, "r", 1, 2]` for a matrix cell.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RowPath(pub Vec<(usize, Selector)>);

impl RowPath {
    /// The root Row.
    pub fn root() -> RowPath {
        RowPath(Vec::new())
    }

    /// Appends a step.
    pub fn push(&mut self, atom: usize, sel: Selector) {
        self.0.push((atom, sel));
    }

    /// Removes the last step.
    pub fn pop(&mut self) {
        self.0.pop();
    }

    /// JSON form.
    pub fn to_json(&self) -> Value {
        let mut out = Vec::new();
        for (i, sel) in &self.0 {
            out.push(json!(i));
            match sel {
                Selector::Slot(s) => out.push(json!(s)),
                Selector::Cell(r, c) => {
                    out.push(json!("r"));
                    out.push(json!(r));
                    out.push(json!(c));
                }
            }
        }
        Value::Array(out)
    }

    /// Parses the JSON form.
    pub fn from_json(v: &Value) -> Result<RowPath, TreeError> {
        let bad = |m: &str| TreeError::BadPath(m.to_string());
        let items = v.as_array().ok_or_else(|| bad("path must be an array"))?;
        let mut it = items.iter();
        let mut path = RowPath::root();
        while let Some(first) = it.next() {
            let idx = first.as_u64().ok_or_else(|| bad("expected atom index"))? as usize;
            let sel = it
                .next()
                .and_then(Value::as_str)
                .ok_or_else(|| bad("expected slot name"))?;
            if sel == "r" {
                let r = it
                    .next()
                    .and_then(Value::as_u64)
                    .ok_or_else(|| bad("expected cell row"))?;
                let c = it
                    .next()
                    .and_then(Value::as_u64)
                    .ok_or_else(|| bad("expected cell col"))?;
                path.push(idx, Selector::Cell(r as usize, c as usize));
            } else {
                path.push(idx, Selector::Slot(sel.to_string()));
            }
        }
        Ok(path)
    }

    /// Resolves to a mutable Row inside `root`.
    pub fn resolve_mut<'a>(&self, root: &'a mut Row) -> Result<&'a mut Row, TreeError> {
        let mut cur = root;
        for (i, sel) in &self.0 {
            let atom = cur
                .get_mut(*i)
                .ok_or_else(|| TreeError::BadPath(format!("no atom at index {i}")))?;
            let Atom::Template(t) = atom else {
                return Err(TreeError::BadPath(format!("atom {i} is not a template")));
            };
            let kind = t.kind();
            cur = match sel {
                Selector::Slot(name) => t
                    .slot_mut(name)
                    .ok_or_else(|| TreeError::BadPath(format!("no slot `{name}` on `{kind}`")))?,
                Selector::Cell(r, c) => t
                    .cell_mut(*r, *c)
                    .ok_or_else(|| TreeError::BadPath(format!("no cell ({r}, {c})")))?,
            };
        }
        Ok(cur)
    }
}

/// The single primitive tree edit (SPEC-001 §9.2): replace `delete` atoms at `start` with `insert`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Splice {
    /// Row being edited.
    pub path: RowPath,
    /// First atom index affected.
    pub start: usize,
    /// Number of atoms removed.
    pub delete: usize,
    /// Atoms inserted at `start`.
    pub insert: Vec<Atom>,
}

impl Splice {
    /// Applies the splice and returns its exact inverse.
    pub fn apply(self, root: &mut Row) -> Result<Splice, TreeError> {
        let row = self.path.resolve_mut(root)?;
        let end = self.start.checked_add(self.delete);
        if self.start > row.len() || end.is_none_or(|e| e > row.len()) {
            return Err(TreeError::OutOfRange {
                len: row.len(),
                start: self.start,
                delete: self.delete,
            });
        }
        let inserted = self.insert.len();
        let removed: Vec<Atom> = row
            .splice(self.start..self.start + self.delete, self.insert)
            .collect();
        Ok(Splice {
            path: self.path,
            start: self.start,
            delete: inserted,
            insert: removed,
        })
    }
}

/// Every Row path in a tree (root first, then depth-first). Useful for tests and fuzzers.
pub fn row_paths(root: &Row) -> Vec<RowPath> {
    fn walk(row: &Row, path: &mut RowPath, out: &mut Vec<RowPath>) {
        out.push(path.clone());
        for (i, atom) in row.iter().enumerate() {
            let Atom::Template(t) = atom else { continue };
            if let crate::Template::Mat { r, .. } = &**t {
                for (ri, cells) in r.iter().enumerate() {
                    for (ci, cell) in cells.iter().enumerate() {
                        path.push(i, Selector::Cell(ri, ci));
                        walk(cell, path, out);
                        path.pop();
                    }
                }
            } else {
                for (name, slot) in t.slots() {
                    path.push(i, Selector::Slot(name.to_string()));
                    walk(slot, path, out);
                    path.pop();
                }
            }
        }
    }
    let mut out = Vec::new();
    walk(root, &mut RowPath::root(), &mut out);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json::{row_from_json, row_to_json};
    use crate::{Template, validate};

    fn sample() -> Row {
        row_from_json(&json!([
            "σ≔", {"k":"frac","n":["F"],"d":["A"]},
            "+", {"k":"mat","o":"[","c":"]","r":[[["1"],["2"]],[["3"],["4"]]]},
            {"k":"unit","u":["MPa"]}
        ]))
        .unwrap()
    }

    #[test]
    fn path_json_roundtrip() {
        for v in [json!([]), json!([3, "n"]), json!([5, "r", 1, 0, 0, "b"])] {
            assert_eq!(RowPath::from_json(&v).unwrap().to_json(), v);
        }
        assert!(RowPath::from_json(&json!(["n"])).is_err());
    }

    #[test]
    fn wrap_in_fraction_and_undo() {
        // Typing `/` after operand `F` in `x≔F` wraps it: Splice(row, 2, 1, [frac{n:F, d:[]}]).
        let mut row = row_from_json(&json!(["x≔F"])).unwrap();
        let original = row.clone();
        let wrap = Splice {
            path: RowPath::root(),
            start: 2,
            delete: 1,
            insert: vec![Atom::t(Template::Frac {
                n: vec![Atom::Char('F')],
                d: vec![],
            })],
        };
        let inverse = wrap.apply(&mut row).unwrap();
        assert_eq!(
            row_to_json(&row),
            json!(["x≔", {"k":"frac","n":["F"],"d":[]}])
        );
        inverse.apply(&mut row).unwrap();
        assert_eq!(row, original);
    }

    #[test]
    fn edits_nested_rows_and_cells() {
        let mut row = sample();
        let path = RowPath::from_json(&json!([4, "r", 1, 1])).unwrap();
        Splice {
            path,
            start: 1,
            delete: 0,
            insert: vec![Atom::Char('0')],
        }
        .apply(&mut row)
        .unwrap();
        let cell = RowPath::from_json(&json!([4, "r", 1, 1])).unwrap();
        assert_eq!(
            row_to_json(cell.resolve_mut(&mut row).unwrap()),
            json!(["40"])
        );
    }

    #[test]
    fn rejects_out_of_range_and_bad_paths() {
        let mut row = sample();
        let s = Splice {
            path: RowPath::root(),
            start: 99,
            delete: 0,
            insert: vec![],
        };
        assert!(matches!(
            s.apply(&mut row),
            Err(TreeError::OutOfRange { .. })
        ));
        let s = Splice {
            path: RowPath::root(),
            start: 0,
            delete: usize::MAX,
            insert: vec![],
        };
        assert!(matches!(
            s.apply(&mut row),
            Err(TreeError::OutOfRange { .. })
        ));
        let bad = RowPath::from_json(&json!([0, "n"])).unwrap();
        assert!(bad.resolve_mut(&mut row).is_err());
        let bad = RowPath::from_json(&json!([2, "zz"])).unwrap();
        assert!(bad.resolve_mut(&mut row).is_err());
    }

    /// Small deterministic PRNG so the property test needs no extra dependencies.
    struct XorShift(u64);
    impl XorShift {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
        fn below(&mut self, n: usize) -> usize {
            (self.next() % n as u64) as usize
        }
    }

    /// SPEC-001 §11 property P1 (subset): random splices keep the tree valid, undo restores it
    /// exactly, and JSON round-trips at every step.
    #[test]
    fn random_splices_undo_exactly() {
        let mut rng = XorShift(0x9E37_79B9_7F4A_7C15);
        for _ in 0..200 {
            let mut row = sample();
            let original = row.clone();
            let mut undo = Vec::new();
            for _ in 0..50 {
                let paths = row_paths(&row);
                let path = paths[rng.below(paths.len())].clone();
                let len = path.resolve_mut(&mut row).unwrap().len();
                let start = rng.below(len + 1);
                let delete = rng.below(len - start + 1);
                let insert = match rng.below(3) {
                    0 => vec![],
                    1 => vec![Atom::Char('x'), Atom::Char('+')],
                    _ => vec![Atom::t(Template::Frac {
                        n: vec![Atom::Char('1')],
                        d: vec![],
                    })],
                };
                undo.push(
                    Splice {
                        path,
                        start,
                        delete,
                        insert,
                    }
                    .apply(&mut row)
                    .unwrap(),
                );
                let rt = row_from_json(&row_to_json(&row)).unwrap();
                assert_eq!(rt, row, "JSON round-trip must be the identity");
            }
            while let Some(inv) = undo.pop() {
                inv.apply(&mut row).unwrap();
            }
            assert_eq!(row, original);
            assert!(validate(&row).is_empty());
        }
    }
}
