//! Compact JSON encoding of the math tree (SPEC-001 §4.2).
//!
//! A Row is a JSON array whose elements are **strings** (runs of character atoms) or
//! **objects** (`{"k": kind, …slots}`). Writers merge adjacent characters into one string.

use serde_json::{Map, Value, json};

use crate::{AccentKind, Atom, GeoAs, LimDir, Row, Template, TreeError};

/// Encodes a Row, merging adjacent characters into string runs.
pub fn row_to_json(row: &Row) -> Value {
    let mut out = Vec::new();
    let mut run = String::new();
    for atom in row {
        match atom {
            Atom::Char(c) => run.push(*c),
            Atom::Template(t) => {
                if !run.is_empty() {
                    out.push(Value::String(std::mem::take(&mut run)));
                }
                out.push(template_to_json(t));
            }
        }
    }
    if !run.is_empty() {
        out.push(Value::String(run));
    }
    Value::Array(out)
}

fn template_to_json(t: &Template) -> Value {
    let mut m = Map::new();
    m.insert("k".into(), json!(t.kind()));
    for (name, row) in t.slots() {
        m.insert(name.into(), row_to_json(row));
    }
    match t {
        Template::Sub { .. } => {
            m.insert("lit".into(), json!(true));
        }
        Template::Fence { o, c, .. } => {
            m.insert("o".into(), json!(o));
            m.insert("c".into(), json!(c));
        }
        Template::Mat { r, o, c } => {
            let rows: Vec<Value> = r
                .iter()
                .map(|cells| Value::Array(cells.iter().map(row_to_json).collect()))
                .collect();
            m.insert("r".into(), Value::Array(rows));
            m.insert("o".into(), json!(o));
            m.insert("c".into(), json!(c));
        }
        Template::Lim { dir: Some(d), .. } => {
            m.insert(
                "dir".into(),
                json!(match d {
                    LimDir::Plus => "+",
                    LimDir::Minus => "-",
                }),
            );
        }
        Template::Deriv { partial: true, .. } => {
            m.insert("partial".into(), json!(true));
        }
        Template::Accent { a, .. } => {
            m.insert("a".into(), json!(a.name()));
        }
        Template::Str { s } => {
            m.insert("s".into(), json!(s));
        }
        Template::Geo { r, r#as } => {
            m.insert("ref".into(), json!(r));
            m.insert("as".into(), json!(r#as.name()));
        }
        _ => {}
    }
    Value::Object(m)
}

/// Decodes a Row.
pub fn row_from_json(v: &Value) -> Result<Row, TreeError> {
    let items = v
        .as_array()
        .ok_or_else(|| err("a Row must be a JSON array"))?;
    let mut row = Row::new();
    for item in items {
        match item {
            Value::String(s) => row.extend(s.chars().map(Atom::Char)),
            Value::Object(m) => row.push(Atom::t(template_from_json(m)?)),
            _ => return Err(err("Row elements must be strings or template objects")),
        }
    }
    Ok(row)
}

fn err(m: &str) -> TreeError {
    TreeError::Json(m.to_string())
}

fn slot(m: &Map<String, Value>, name: &str) -> Result<Row, TreeError> {
    match m.get(name) {
        Some(v) => row_from_json(v),
        None => Ok(Row::new()),
    }
}

fn opt_slot(m: &Map<String, Value>, name: &str) -> Result<Option<Row>, TreeError> {
    m.get(name).map(row_from_json).transpose()
}

fn string(m: &Map<String, Value>, name: &str) -> Result<String, TreeError> {
    match m.get(name) {
        None => Ok(String::new()),
        Some(Value::String(s)) => Ok(s.clone()),
        Some(_) => Err(TreeError::Json(format!("field `{name}` must be a string"))),
    }
}

fn template_from_json(m: &Map<String, Value>) -> Result<Template, TreeError> {
    let k = m
        .get("k")
        .and_then(Value::as_str)
        .ok_or_else(|| err("template object needs a string `k`"))?;
    Ok(match k {
        "frac" => Template::Frac {
            n: slot(m, "n")?,
            d: slot(m, "d")?,
        },
        "sup" => Template::Sup { e: slot(m, "e")? },
        // `lit` is required by writers; readers accept its absence as `true`.
        "sub" => Template::Sub { s: slot(m, "s")? },
        "idx" => Template::Idx { s: slot(m, "s")? },
        "sqrt" => Template::Sqrt {
            b: slot(m, "b")?,
            i: opt_slot(m, "i")?,
        },
        "fence" => Template::Fence {
            o: string(m, "o")?,
            c: string(m, "c")?,
            b: slot(m, "b")?,
        },
        "mat" => {
            let rows = m
                .get("r")
                .and_then(Value::as_array)
                .ok_or_else(|| err("`mat` needs an array `r`"))?;
            let mut r = Vec::with_capacity(rows.len());
            for cells in rows {
                let cells = cells
                    .as_array()
                    .ok_or_else(|| err("`mat.r` rows must be arrays"))?;
                r.push(cells.iter().map(row_from_json).collect::<Result<_, _>>()?);
            }
            Template::Mat {
                r,
                o: string(m, "o")?,
                c: string(m, "c")?,
            }
        }
        "int" => Template::Int {
            lo: slot(m, "lo")?,
            hi: slot(m, "hi")?,
            b: slot(m, "b")?,
            v: slot(m, "v")?,
        },
        "sum" | "prod" => {
            let (v, lo, hi, b) = (slot(m, "v")?, slot(m, "lo")?, slot(m, "hi")?, slot(m, "b")?);
            if k == "sum" {
                Template::Sum { v, lo, hi, b }
            } else {
                Template::Prod { v, lo, hi, b }
            }
        }
        "lim" => Template::Lim {
            v: slot(m, "v")?,
            to: slot(m, "to")?,
            b: slot(m, "b")?,
            dir: match m.get("dir").and_then(Value::as_str) {
                None => None,
                Some("+") => Some(LimDir::Plus),
                Some("-") => Some(LimDir::Minus),
                Some(_) => return Err(err("`lim.dir` must be \"+\" or \"-\"")),
            },
        },
        "deriv" => Template::Deriv {
            b: slot(m, "b")?,
            v: slot(m, "v")?,
            n: opt_slot(m, "n")?,
            partial: m.get("partial").and_then(Value::as_bool).unwrap_or(false),
        },
        "accent" => Template::Accent {
            a: m.get("a")
                .and_then(Value::as_str)
                .and_then(AccentKind::from_name)
                .ok_or_else(|| err("`accent.a` must be a known accent kind"))?,
            b: slot(m, "b")?,
        },
        "unit" => Template::Unit { u: slot(m, "u")? },
        "str" => Template::Str { s: string(m, "s")? },
        "geo" => {
            let r = string(m, "ref")?;
            if !r.contains('#') {
                return Err(err("`geo.ref` must be \"<region id>#<object id>\""));
            }
            let r#as = m
                .get("as")
                .and_then(Value::as_str)
                .and_then(GeoAs::from_name)
                .ok_or_else(|| err("`geo.as` must be a known reference kind"))?;
            Template::Geo { r, r#as }
        }
        other => return Err(TreeError::Json(format!("unknown template kind `{other}`"))),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn roundtrip(v: Value) {
        let row = row_from_json(&v).unwrap();
        assert_eq!(row_to_json(&row), v);
    }

    #[test]
    fn spec_examples_roundtrip() {
        // SPEC-001 §4.2 examples.
        roundtrip(json!(["σ", {"k":"sub","lit":true,"s":["y"]}, "≔250", {"k":"unit","u":["MPa"]}]));
        roundtrip(json!(["A≔", {"k":"frac","n":["πd",{"k":"sup","e":["2"]}],"d":["4"]}]));
        roundtrip(json!(["F≔12.5", {"k":"unit","u":["kN"]}]));
    }

    #[test]
    fn all_template_kinds_roundtrip() {
        roundtrip(json!([
            {"k":"sqrt","b":["x"],"i":["3"]},
            {"k":"fence","o":"(","c":")","b":["a+b"]},
            {"k":"mat","o":"[","c":"]","r":[[["1"],["2"]],[["3"],["4"]]]},
            {"k":"int","lo":["0"],"hi":["1"],"b":["x"],"v":["x"]},
            {"k":"sum","v":["k"],"lo":["1"],"hi":["10"],"b":["k"]},
            {"k":"prod","v":["k"],"lo":["1"],"hi":["n"],"b":["k"]},
            {"k":"lim","v":["x"],"to":["0"],"b":["x"],"dir":"+"},
            {"k":"deriv","b":["f"],"v":["t"],"n":["2"],"partial":true},
            {"k":"accent","a":"vec","b":["v"]},
            {"k":"idx","s":["2"]},
            {"k":"str","s":"hello"}
        ]));
    }

    #[test]
    fn runs_are_merged_on_write() {
        let row = row_from_json(&json!(["ab", "c"])).unwrap();
        assert_eq!(row.len(), 3);
        assert_eq!(row_to_json(&row), json!(["abc"]));
    }

    #[test]
    fn atoms_are_unicode_scalars() {
        let row = row_from_json(&json!(["σ≔2"])).unwrap();
        assert_eq!(row.len(), 3);
    }

    #[test]
    fn rejects_bad_input() {
        assert!(row_from_json(&json!({"k":"frac"})).is_err());
        assert!(row_from_json(&json!([1])).is_err());
        assert!(row_from_json(&json!([{"k":"nope"}])).is_err());
        assert!(row_from_json(&json!([{"k":"mat","r":"x"}])).is_err());
        assert!(row_from_json(&json!([{"k":"accent","a":"zz","b":[]}])).is_err());
    }
}

#[cfg(test)]
mod geo_tests {
    use super::*;

    /// SPEC-011 §4.4 worked example: tap AB, type ≅, tap CD.
    #[test]
    fn geo_references_roundtrip() {
        let v = json!([
            {"k":"geo","ref":"D1#s1","as":"seg"}, "≅", {"k":"geo","ref":"D1#s2","as":"seg"}
        ]);
        let row = row_from_json(&v).unwrap();
        assert_eq!(row.len(), 3);
        assert_eq!(row_to_json(&row), v);
        assert!(crate::validate(&row).is_empty());
        assert!(row_from_json(&json!([{"k":"geo","ref":"nohash","as":"seg"}])).is_err());
        assert!(row_from_json(&json!([{"k":"geo","ref":"D1#a","as":"zz"}])).is_err());
        assert!(GeoAs::MAngle.is_measure() && !GeoAs::Seg.is_measure());
    }
}
