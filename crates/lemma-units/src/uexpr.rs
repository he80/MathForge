//! Unit expressions (SPEC-001 §5.4): `kN`, `m/s²`, `J/(kg·K)`, `kg/m s`, `lbf·s^2/ft`.
//!
//! Implicit juxtaposition binds tighter than explicit `·` and `/`, so `kg/m s` is
//! `kg/(m·s)`; that case is flagged [`ParsedUnit::ambiguous_slash`] (`W-AMBIGUOUS-SLASH`).

use std::fmt;

use crate::dim::Exp;
use crate::format::superscript;

/// A parsed unit expression.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum UExpr {
    /// A unit symbol, possibly prefixed (`kN`) — resolved against the database later.
    Sym(String),
    /// A numeric factor (allowed in definitions: `0.45359237 kg`).
    Num(String),
    /// Product.
    Mul(Box<UExpr>, Box<UExpr>),
    /// Quotient.
    Div(Box<UExpr>, Box<UExpr>),
    /// Rational power.
    Pow(Box<UExpr>, Exp),
}

/// Result of [`parse_unit_expr`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ParsedUnit {
    /// The expression.
    pub expr: UExpr,
    /// `/` was followed by an implicit product (`kg/m s`).
    pub ambiguous_slash: bool,
}

#[derive(Clone, Debug, PartialEq)]
enum Tok {
    Sym(String),
    Num(String),
    Times,
    Slash,
    Caret,
    Minus,
    LParen,
    RParen,
    Sup(i64),
}

fn is_sym_char(c: char) -> bool {
    c.is_alphabetic() || c == '°' || c == '_'
}

fn sup_digit(c: char) -> Option<i64> {
    "⁰¹²³⁴⁵⁶⁷⁸⁹".chars().position(|d| d == c).map(|p| p as i64)
}

fn lex(s: &str) -> Result<Vec<Tok>, String> {
    let cs: Vec<char> = s.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < cs.len() {
        let c = cs[i];
        if c.is_whitespace() {
            i += 1;
        } else if c.is_ascii_digit() || c == '.' {
            let start = i;
            while i < cs.len() && (cs[i].is_ascii_digit() || cs[i] == '.') {
                i += 1;
            }
            if i < cs.len() && (cs[i] == 'e' || cs[i] == 'E') {
                let mut j = i + 1;
                if j < cs.len() && matches!(cs[j], '-' | '+' | '−') {
                    j += 1;
                }
                if j < cs.len() && cs[j].is_ascii_digit() {
                    while j < cs.len() && cs[j].is_ascii_digit() {
                        j += 1;
                    }
                    i = j;
                }
            }
            out.push(Tok::Num(cs[start..i].iter().collect()));
        } else if is_sym_char(c) {
            let start = i;
            while i < cs.len() && is_sym_char(cs[i]) {
                i += 1;
            }
            out.push(Tok::Sym(cs[start..i].iter().collect()));
        } else if c == '⁻' || sup_digit(c).is_some() {
            let negative = c == '⁻';
            if negative {
                i += 1;
            }
            let start = i;
            let mut v: i64 = 0;
            while let Some(d) = cs.get(i).copied().and_then(sup_digit) {
                v = v
                    .checked_mul(10)
                    .and_then(|v| v.checked_add(d))
                    .ok_or("exponent too large")?;
                i += 1;
            }
            if i == start {
                return Err("superscript minus without digits".into());
            }
            out.push(Tok::Sup(if negative { -v } else { v }));
        } else {
            out.push(match c {
                '·' | '*' | '⋅' | '×' => Tok::Times,
                '/' => Tok::Slash,
                '^' => Tok::Caret,
                '-' | '−' => Tok::Minus,
                '(' => Tok::LParen,
                ')' => Tok::RParen,
                _ => return Err(format!("unexpected character `{c}` in unit")),
            });
            i += 1;
        }
    }
    Ok(out)
}

struct Parser {
    toks: Vec<Tok>,
    pos: usize,
    ambiguous: bool,
}

impl Parser {
    fn peek(&self) -> Option<&Tok> {
        self.toks.get(self.pos)
    }

    fn eat(&mut self, t: &Tok) -> bool {
        if self.peek() == Some(t) {
            self.pos += 1;
            true
        } else {
            false
        }
    }

    fn expr(&mut self) -> Result<UExpr, String> {
        let (mut lhs, _) = self.term()?;
        loop {
            if self.eat(&Tok::Times) {
                let (rhs, _) = self.term()?;
                lhs = UExpr::Mul(Box::new(lhs), Box::new(rhs));
            } else if self.eat(&Tok::Slash) {
                let (rhs, factors) = self.term()?;
                if factors > 1 {
                    self.ambiguous = true;
                }
                lhs = UExpr::Div(Box::new(lhs), Box::new(rhs));
            } else {
                return Ok(lhs);
            }
        }
    }

    /// Implicit product of factors; returns the factor count.
    fn term(&mut self) -> Result<(UExpr, usize), String> {
        let mut lhs = self.factor()?;
        let mut n = 1;
        while matches!(self.peek(), Some(Tok::Sym(_) | Tok::Num(_) | Tok::LParen)) {
            let rhs = self.factor()?;
            lhs = UExpr::Mul(Box::new(lhs), Box::new(rhs));
            n += 1;
        }
        Ok((lhs, n))
    }

    fn factor(&mut self) -> Result<UExpr, String> {
        let base = self.atom()?;
        match self.peek().cloned() {
            Some(Tok::Sup(v)) => {
                self.pos += 1;
                Ok(UExpr::Pow(
                    Box::new(base),
                    Exp::int(v).map_err(|e| e.to_string())?,
                ))
            }
            Some(Tok::Caret) => {
                self.pos += 1;
                let e = self.exponent()?;
                Ok(UExpr::Pow(Box::new(base), e))
            }
            _ => Ok(base),
        }
    }

    fn exponent(&mut self) -> Result<Exp, String> {
        let paren = self.eat(&Tok::LParen);
        let negative = self.eat(&Tok::Minus);
        let n = self.int()?;
        let d = if paren && self.eat(&Tok::Slash) {
            self.int()?
        } else {
            1
        };
        if paren && !self.eat(&Tok::RParen) {
            return Err("expected `)` in exponent".into());
        }
        Exp::new(if negative { -n } else { n }, d).map_err(|e| e.to_string())
    }

    fn int(&mut self) -> Result<i64, String> {
        match self.toks.get(self.pos).cloned() {
            Some(Tok::Num(s)) => {
                self.pos += 1;
                s.parse()
                    .map_err(|_| format!("`{s}` is not an integer exponent"))
            }
            _ => Err("expected an integer exponent".into()),
        }
    }

    fn atom(&mut self) -> Result<UExpr, String> {
        match self.toks.get(self.pos).cloned() {
            Some(Tok::Sym(s)) => {
                self.pos += 1;
                Ok(UExpr::Sym(s))
            }
            Some(Tok::Num(s)) => {
                self.pos += 1;
                Ok(UExpr::Num(s))
            }
            Some(Tok::LParen) => {
                self.pos += 1;
                let e = self.expr()?;
                if !self.eat(&Tok::RParen) {
                    return Err("expected `)`".into());
                }
                Ok(e)
            }
            Some(t) => Err(format!("unexpected {t:?} in unit")),
            None => Err("unit expression ends unexpectedly".into()),
        }
    }
}

/// Parses a unit expression.
pub fn parse_unit_expr(s: &str) -> Result<ParsedUnit, String> {
    let toks = lex(s)?;
    if toks.is_empty() {
        return Err("empty unit".into());
    }
    let mut p = Parser {
        toks,
        pos: 0,
        ambiguous: false,
    };
    let expr = p.expr()?;
    if p.pos != p.toks.len() {
        return Err(format!("unexpected {:?} in unit", p.toks[p.pos]));
    }
    Ok(ParsedUnit {
        expr,
        ambiguous_slash: p.ambiguous,
    })
}

impl fmt::Display for UExpr {
    /// Canonical text: `·` for products, parentheses around compound denominators.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            UExpr::Sym(s) | UExpr::Num(s) => write!(f, "{s}"),
            UExpr::Mul(a, b) => {
                let wrap = |e: &UExpr| matches!(e, UExpr::Div(..));
                write_part(f, a, wrap(a))?;
                write!(f, "·")?;
                write_part(f, b, wrap(b))
            }
            UExpr::Div(a, b) => {
                write_part(f, a, false)?;
                write!(f, "/")?;
                write_part(f, b, matches!(**b, UExpr::Mul(..) | UExpr::Div(..)))
            }
            UExpr::Pow(a, e) => {
                write_part(f, a, !matches!(**a, UExpr::Sym(_)))?;
                if e.den() == 1 {
                    write!(f, "{}", superscript(i64::from(e.num())))
                } else {
                    write!(f, "^({e})")
                }
            }
        }
    }
}

fn write_part(f: &mut fmt::Formatter<'_>, e: &UExpr, paren: bool) -> fmt::Result {
    if paren {
        write!(f, "({e})")
    } else {
        write!(f, "{e}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn canon(s: &str) -> String {
        parse_unit_expr(s).unwrap().expr.to_string()
    }

    #[test]
    fn parses_and_canonicalizes() {
        assert_eq!(canon("kN"), "kN");
        assert_eq!(canon("m/s²"), "m/s²");
        assert_eq!(canon("m/s^2"), "m/s²");
        assert_eq!(canon("J/(kg·K)"), "J/(kg·K)");
        assert_eq!(canon("kg*m/s^2"), "kg·m/s²");
        assert_eq!(canon("Hz^(1/2)"), "Hz^(1/2)");
        assert_eq!(canon("m^-1"), "m⁻¹");
        assert_eq!(canon("0.45359237 kg"), "0.45359237·kg");
        assert_eq!(canon("°C"), "°C");
    }

    #[test]
    fn implicit_product_binds_tighter_than_slash() {
        let p = parse_unit_expr("kg/m s").unwrap();
        assert!(p.ambiguous_slash);
        assert_eq!(p.expr.to_string(), "kg/(m·s)");
        assert!(!parse_unit_expr("kg/(m s)").unwrap().ambiguous_slash);
        assert!(!parse_unit_expr("N·m/s").unwrap().ambiguous_slash);
    }

    #[test]
    fn rejects_malformed_units() {
        for bad in ["", "m/", "(m", "m^", "m^x", "m&s", "⁻"] {
            assert!(parse_unit_expr(bad).is_err(), "{bad:?} should not parse");
        }
    }
}
