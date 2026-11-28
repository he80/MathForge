/// A Row: an ordered sequence of atoms. Every template slot is a Row; an empty Row is a placeholder.
pub type Row = Vec<Atom>;

/// One element of a Row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Atom {
    /// A character atom (one Unicode scalar value).
    Char(char),
    /// A structural template.
    Template(Box<Template>),
}

impl Atom {
    /// Convenience constructor for a template atom.
    pub fn t(t: Template) -> Atom {
        Atom::Template(Box::new(t))
    }
}

/// Accent kinds for [`Template::Accent`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AccentKind {
    /// Arrow (vector).
    Vec,
    /// Hat.
    Hat,
    /// Bar.
    Bar,
    /// Single dot (time derivative).
    Dot,
    /// Double dot.
    Ddot,
    /// Tilde.
    Tilde,
}

impl AccentKind {
    /// JSON name.
    pub fn name(self) -> &'static str {
        match self {
            AccentKind::Vec => "vec",
            AccentKind::Hat => "hat",
            AccentKind::Bar => "bar",
            AccentKind::Dot => "dot",
            AccentKind::Ddot => "ddot",
            AccentKind::Tilde => "tilde",
        }
    }

    /// Parses a JSON name.
    pub fn from_name(s: &str) -> Option<AccentKind> {
        Some(match s {
            "vec" => AccentKind::Vec,
            "hat" => AccentKind::Hat,
            "bar" => AccentKind::Bar,
            "dot" => AccentKind::Dot,
            "ddot" => AccentKind::Ddot,
            "tilde" => AccentKind::Tilde,
            _ => return None,
        })
    }
}

/// How a [`Template::Geo`] reference presents its object (SPEC-011 §4.1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GeoAs {
    /// A point (`A`).
    Point,
    /// A segment as a figure (`AB` with overline).
    Seg,
    /// A segment's length — a measure (`AB`).
    Len,
    /// A line.
    Line,
    /// A ray.
    Ray,
    /// An angle as a figure (`∠ABC`).
    Angle,
    /// An angle's measure (`m∠ABC`).
    MAngle,
    /// A triangle (`△ABC`).
    Tri,
    /// A polygon (`ABCD`).
    Poly,
    /// A circle (`⊙O`).
    Circle,
    /// An arc.
    Arc,
}

impl GeoAs {
    const NAMES: [(GeoAs, &'static str); 11] = [
        (GeoAs::Point, "point"),
        (GeoAs::Seg, "seg"),
        (GeoAs::Len, "len"),
        (GeoAs::Line, "line"),
        (GeoAs::Ray, "ray"),
        (GeoAs::Angle, "angle"),
        (GeoAs::MAngle, "mangle"),
        (GeoAs::Tri, "tri"),
        (GeoAs::Poly, "poly"),
        (GeoAs::Circle, "circle"),
        (GeoAs::Arc, "arc"),
    ];

    /// JSON name.
    pub fn name(self) -> &'static str {
        Self::NAMES
            .iter()
            .find(|(g, _)| *g == self)
            .map_or("point", |(_, n)| n)
    }

    /// Parses a JSON name.
    pub fn from_name(s: &str) -> Option<GeoAs> {
        Self::NAMES.iter().find(|(_, n)| *n == s).map(|(g, _)| *g)
    }

    /// True for measures, which evaluate to numbers (`len`, `mangle`).
    pub fn is_measure(self) -> bool {
        matches!(self, GeoAs::Len | GeoAs::MAngle)
    }
}

/// One-sided limit direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LimDir {
    /// From above (`+`).
    Plus,
    /// From below (`-`).
    Minus,
}

/// Structural templates (SPEC-001 §4.2). Field names match the JSON slot names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Template {
    /// Fraction.
    Frac {
        /// Numerator.
        n: Row,
        /// Denominator.
        d: Row,
    },
    /// Superscript (postfix; attaches to the preceding operand).
    Sup {
        /// Exponent.
        e: Row,
    },
    /// Literal subscript — part of the preceding identifier's name.
    Sub {
        /// Subscript text.
        s: Row,
    },
    /// Index subscript — element access.
    Idx {
        /// Index expression(s).
        s: Row,
    },
    /// Root; `i` absent means square root.
    Sqrt {
        /// Radicand.
        b: Row,
        /// Optional index.
        i: Option<Row>,
    },
    /// Delimited group.
    Fence {
        /// Opening delimiter (may be empty).
        o: String,
        /// Closing delimiter (may be empty).
        c: String,
        /// Body.
        b: Row,
    },
    /// Matrix / vector (rectangular, at least 1×1).
    Mat {
        /// Cells, row-major.
        r: Vec<Vec<Row>>,
        /// Opening delimiter.
        o: String,
        /// Closing delimiter.
        c: String,
    },
    /// Integral (empty bounds = indefinite).
    Int {
        /// Lower bound.
        lo: Row,
        /// Upper bound.
        hi: Row,
        /// Integrand.
        b: Row,
        /// Variable of integration.
        v: Row,
    },
    /// Sum `Σ_{v=lo}^{hi} b`.
    Sum {
        /// Index variable.
        v: Row,
        /// Lower bound.
        lo: Row,
        /// Upper bound.
        hi: Row,
        /// Body.
        b: Row,
    },
    /// Product `Π_{v=lo}^{hi} b`.
    Prod {
        /// Index variable.
        v: Row,
        /// Lower bound.
        lo: Row,
        /// Upper bound.
        hi: Row,
        /// Body.
        b: Row,
    },
    /// Limit.
    Lim {
        /// Variable.
        v: Row,
        /// Target value.
        to: Row,
        /// Body.
        b: Row,
        /// Optional one-sided direction.
        dir: Option<LimDir>,
    },
    /// Derivative `dⁿ/dvⁿ b`.
    Deriv {
        /// Body.
        b: Row,
        /// Variable.
        v: Row,
        /// Optional order.
        n: Option<Row>,
        /// Partial derivative.
        partial: bool,
    },
    /// Accent over content.
    Accent {
        /// Accent kind.
        a: AccentKind,
        /// Content.
        b: Row,
    },
    /// Unit expression context — how "this `m` is a meter" is recorded.
    Unit {
        /// Unit expression.
        u: Row,
    },
    /// Reference to a geometry-diagram object (SPEC-011 §4.1). Rendered with the object's
    /// current label, so renames propagate.
    Geo {
        /// `"<region id>#<object id>"`.
        r: String,
        /// How the object is referenced (`seg`, `len`, `angle`, …).
        r#as: GeoAs,
    },
    /// String literal.
    Str {
        /// Text.
        s: String,
    },
}

impl Template {
    /// The JSON `k` value.
    pub fn kind(&self) -> &'static str {
        match self {
            Template::Frac { .. } => "frac",
            Template::Sup { .. } => "sup",
            Template::Sub { .. } => "sub",
            Template::Idx { .. } => "idx",
            Template::Sqrt { .. } => "sqrt",
            Template::Fence { .. } => "fence",
            Template::Mat { .. } => "mat",
            Template::Int { .. } => "int",
            Template::Sum { .. } => "sum",
            Template::Prod { .. } => "prod",
            Template::Lim { .. } => "lim",
            Template::Deriv { .. } => "deriv",
            Template::Accent { .. } => "accent",
            Template::Unit { .. } => "unit",
            Template::Geo { .. } => "geo",
            Template::Str { .. } => "str",
        }
    }

    /// Named Row slots present on this template, in a stable order (matrix cells excluded).
    pub fn slots(&self) -> Vec<(&'static str, &Row)> {
        match self {
            Template::Frac { n, d } => vec![("n", n), ("d", d)],
            Template::Sup { e } => vec![("e", e)],
            Template::Sub { s } | Template::Idx { s } => vec![("s", s)],
            Template::Sqrt { b, i } => {
                let mut v = vec![("b", b)];
                if let Some(i) = i {
                    v.push(("i", i));
                }
                v
            }
            Template::Fence { b, .. } => vec![("b", b)],
            Template::Mat { .. } | Template::Geo { .. } | Template::Str { .. } => vec![],
            Template::Int { lo, hi, b, v } => vec![("lo", lo), ("hi", hi), ("b", b), ("v", v)],
            Template::Sum { v, lo, hi, b } | Template::Prod { v, lo, hi, b } => {
                vec![("v", v), ("lo", lo), ("hi", hi), ("b", b)]
            }
            Template::Lim { v, to, b, .. } => vec![("v", v), ("to", to), ("b", b)],
            Template::Deriv { b, v, n, .. } => {
                let mut out = vec![("b", b), ("v", v)];
                if let Some(n) = n {
                    out.push(("n", n));
                }
                out
            }
            Template::Accent { b, .. } => vec![("b", b)],
            Template::Unit { u } => vec![("u", u)],
        }
    }

    /// Mutable access to a named Row slot.
    pub fn slot_mut(&mut self, name: &str) -> Option<&mut Row> {
        match (self, name) {
            (Template::Frac { n, .. }, "n") => Some(n),
            (Template::Frac { d, .. }, "d") => Some(d),
            (Template::Sup { e }, "e") => Some(e),
            (Template::Sub { s } | Template::Idx { s }, "s") => Some(s),
            (Template::Sqrt { b, .. }, "b") => Some(b),
            (Template::Sqrt { i, .. }, "i") => i.as_mut(),
            (Template::Fence { b, .. }, "b") => Some(b),
            (Template::Int { lo, .. }, "lo") => Some(lo),
            (Template::Int { hi, .. }, "hi") => Some(hi),
            (Template::Int { b, .. }, "b") => Some(b),
            (Template::Int { v, .. }, "v") => Some(v),
            (Template::Sum { v, .. } | Template::Prod { v, .. }, "v") => Some(v),
            (Template::Sum { lo, .. } | Template::Prod { lo, .. }, "lo") => Some(lo),
            (Template::Sum { hi, .. } | Template::Prod { hi, .. }, "hi") => Some(hi),
            (Template::Sum { b, .. } | Template::Prod { b, .. }, "b") => Some(b),
            (Template::Lim { v, .. }, "v") => Some(v),
            (Template::Lim { to, .. }, "to") => Some(to),
            (Template::Lim { b, .. }, "b") => Some(b),
            (Template::Deriv { b, .. }, "b") => Some(b),
            (Template::Deriv { v, .. }, "v") => Some(v),
            (Template::Deriv { n, .. }, "n") => n.as_mut(),
            (Template::Accent { b, .. }, "b") => Some(b),
            (Template::Unit { u }, "u") => Some(u),
            _ => None,
        }
    }

    /// Mutable access to a matrix cell.
    pub fn cell_mut(&mut self, row: usize, col: usize) -> Option<&mut Row> {
        match self {
            Template::Mat { r, .. } => r.get_mut(row).and_then(|cells| cells.get_mut(col)),
            _ => None,
        }
    }

    /// Mutable access to every Row slot including matrix cells (used by recursive passes).
    pub(crate) fn rows_mut(&mut self) -> Vec<&mut Row> {
        match self {
            Template::Frac { n, d } => vec![n, d],
            Template::Sup { e } => vec![e],
            Template::Sub { s } | Template::Idx { s } => vec![s],
            Template::Sqrt { b, i } => {
                let mut v = vec![b];
                if let Some(i) = i {
                    v.push(i);
                }
                v
            }
            Template::Fence { b, .. } | Template::Accent { b, .. } => vec![b],
            Template::Mat { r, .. } => r.iter_mut().flat_map(|row| row.iter_mut()).collect(),
            Template::Int { lo, hi, b, v } => vec![lo, hi, b, v],
            Template::Sum { v, lo, hi, b } | Template::Prod { v, lo, hi, b } => vec![v, lo, hi, b],
            Template::Lim { v, to, b, .. } => vec![v, to, b],
            Template::Deriv { b, v, n, .. } => {
                let mut out = vec![b, v];
                if let Some(n) = n {
                    out.push(n);
                }
                out
            }
            Template::Unit { u } => vec![u],
            Template::Geo { .. } | Template::Str { .. } => vec![],
        }
    }
}
