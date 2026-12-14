//! The stroke stream `ink/<page>.strokes` (SPEC-001 §10.4): a page's handwriting, binary and
//! little-endian. This reads it, and writes it (for tests and tools); the app writes the same.
//!
//! As built: version 1 with the per-stroke `u32 byteLen` after the ULID (the bytes that follow,
//! to the stroke's end), so strokes with channels a reader doesn't know are skipped; with channel
//! P the first point's pressure follows `t0_ms_low`.

/// A tool of the stream's tool table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tool {
    /// 0 pen, 1 highlighter, 2 shape.
    pub kind: u8,
    /// Colour, `0xRRGGBBAA`.
    pub rgba: u32,
    /// Base width, lu.
    pub width: u16,
}

/// One stroke, in lu on the page (y down).
#[derive(Clone, Debug, PartialEq)]
pub struct Stroke {
    /// ULID, as text.
    pub id: String,
    /// Its tool.
    pub tool: Tool,
    /// Points, lu.
    pub points: Vec<[i32; 2]>,
    /// Pressure per point (0–4095), when recorded.
    pub pressure: Option<Vec<u16>>,
}

const MAGIC: &[u8; 4] = b"LMST";
const P: u8 = 1;
const CROCKFORD: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

struct In<'a> {
    b: &'a [u8],
    at: usize,
}

impl<'a> In<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        let end = self
            .at
            .checked_add(n)
            .filter(|&e| e <= self.b.len())
            .ok_or("the stroke stream ends early")?;
        let out = &self.b[self.at..end];
        self.at = end;
        Ok(out)
    }
    fn u8(&mut self) -> Result<u8, String> {
        Ok(self.take(1)?[0])
    }
    fn u16(&mut self) -> Result<u16, String> {
        let b = self.take(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }
    fn u32(&mut self) -> Result<u32, String> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
    fn varint(&mut self) -> Result<u64, String> {
        let mut n = 0u64;
        for i in 0..9 {
            let x = self.u8()?;
            n |= u64::from(x & 0x7f) << (7 * i);
            if x & 0x80 == 0 {
                return Ok(n);
            }
        }
        Err("a number in the stroke stream is too long".into())
    }
    fn zigzag(&mut self) -> Result<i64, String> {
        let n = self.varint()?;
        Ok((n >> 1) as i64 ^ -((n & 1) as i64))
    }
}

fn ulid_text(b: &[u8]) -> String {
    let n = b.iter().fold(0u128, |n, &x| (n << 8) | u128::from(x));
    (0..26)
        .rev()
        .map(|i| CROCKFORD[((n >> (5 * i)) & 31) as usize] as char)
        .collect()
}

fn ulid_bytes(id: &str) -> [u8; 16] {
    let n = id.bytes().fold(0u128, |n, c| {
        let d = CROCKFORD
            .iter()
            .position(|&x| x == c.to_ascii_uppercase())
            .unwrap_or(0);
        (n << 5) | d as u128
    });
    n.to_be_bytes()
}

/// Reads a stroke stream. Strokes with unknown channels are skipped; a damaged stream is an error.
pub fn read(bytes: &[u8]) -> Result<Vec<Stroke>, String> {
    let mut r = In { b: bytes, at: 0 };
    if r.take(4)? != MAGIC {
        return Err("not a stroke stream".into());
    }
    let version = r.u16()?;
    if version != 1 {
        return Err(format!("stroke stream version {version} is not supported"));
    }
    r.u16()?; // flags
    let count = r.u32()?;
    let tools = (0..r.u16()?)
        .map(|_| {
            let kind = r.u8()?;
            let rgba = r.u32()?;
            let width = r.u16()?;
            r.u8()?; // pressure curve
            Ok(Tool { kind, rgba, width })
        })
        .collect::<Result<Vec<_>, String>>()?;
    let mut out = Vec::new();
    for _ in 0..count {
        let id = ulid_text(r.take(16)?);
        let len = r.u32()? as usize;
        let mut s = In {
            b: r.take(len)?,
            at: 0,
        };
        let tool = tools.get(s.varint()? as usize).copied();
        let n = s.varint()?;
        let channels = s.u8()?;
        let Some(tool) = tool.filter(|_| channels & !P == 0) else {
            continue;
        };
        let (mut x, mut y) = (s.u32()? as i32, s.u32()? as i32);
        s.u32()?; // t0_ms_low
        let mut points = vec![[x, y]];
        let mut pressure = Vec::new();
        if channels & P != 0 {
            pressure.push(s.u16()?);
        }
        for _ in 1..n {
            x = x.wrapping_add(s.zigzag()? as i32);
            y = y.wrapping_add(s.zigzag()? as i32);
            points.push([x, y]);
            if channels & P != 0 {
                pressure.push(s.u16()?);
            }
        }
        out.push(Stroke {
            id,
            tool,
            points,
            pressure: (channels & P != 0).then_some(pressure),
        });
    }
    Ok(out)
}

/// Writes a stroke stream.
pub fn write(strokes: &[Stroke]) -> Vec<u8> {
    let mut tools: Vec<Tool> = Vec::new();
    for s in strokes {
        if !tools.contains(&s.tool) {
            tools.push(s.tool);
        }
    }
    let mut o = MAGIC.to_vec();
    o.extend(1u16.to_le_bytes());
    o.extend(0u16.to_le_bytes());
    o.extend((strokes.len() as u32).to_le_bytes());
    o.extend((tools.len() as u16).to_le_bytes());
    for t in &tools {
        o.push(t.kind);
        o.extend(t.rgba.to_le_bytes());
        o.extend(t.width.to_le_bytes());
        o.push(0);
    }
    let varint = |b: &mut Vec<u8>, mut n: u64| {
        while n >= 0x80 {
            b.push((n as u8 & 0x7f) | 0x80);
            n >>= 7;
        }
        b.push(n as u8);
    };
    for s in strokes {
        o.extend(ulid_bytes(&s.id));
        let mut b = Vec::new();
        let tool = tools.iter().position(|t| *t == s.tool).unwrap_or(0);
        varint(&mut b, tool as u64);
        varint(&mut b, s.points.len() as u64);
        let pressure = s.pressure.as_ref().filter(|p| p.len() == s.points.len());
        b.push(if pressure.is_some() { P } else { 0 });
        let first = s.points.first().copied().unwrap_or([0, 0]);
        b.extend(first[0].to_le_bytes());
        b.extend(first[1].to_le_bytes());
        b.extend(0u32.to_le_bytes());
        if let Some(p) = pressure {
            b.extend(p[0].to_le_bytes());
        }
        for i in 1..s.points.len() {
            for k in 0..2 {
                let d = i64::from(s.points[i][k]) - i64::from(s.points[i - 1][k]);
                varint(&mut b, ((d << 1) ^ (d >> 63)) as u64);
            }
            if let Some(p) = pressure {
                b.extend(p[i].to_le_bytes());
            }
        }
        o.extend((b.len() as u32).to_le_bytes());
        o.extend(b);
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stroke(id: &str, points: Vec<[i32; 2]>, pressure: Option<Vec<u16>>) -> Stroke {
        Stroke {
            id: id.into(),
            tool: Tool {
                kind: 0,
                rgba: 0x2f6f_dbff,
                width: 66,
            },
            points,
            pressure,
        }
    }

    #[test]
    fn round_trip() {
        let strokes = vec![
            stroke(
                "01JDX6Z5K3V8Q4M2N7P9R0S1T2",
                vec![[100, 200], [130, 260], [-5, 4000]],
                Some(vec![0, 2000, 4095]),
            ),
            stroke("01JDX6Z5K3V8Q4M2N7P9R0S1T3", vec![[7, 8]], None),
        ];
        assert_eq!(read(&write(&strokes)).unwrap(), strokes);
    }

    #[test]
    fn unknown_channels_are_skipped_and_damage_is_reported() {
        let mut b = write(&[
            stroke("01JDX6Z5K3V8Q4M2N7P9R0S1T2", vec![[0, 0], [5, 5]], None),
            stroke("01JDX6Z5K3V8Q4M2N7P9R0S1T4", vec![[1, 1]], None),
        ]);
        // header 14, one tool 8, ULID 16, byteLen 4, tool index 1, count 1: the channels byte.
        b[14 + 8 + 16 + 4 + 2] = 0x40;
        let s = read(&b).unwrap();
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].id, "01JDX6Z5K3V8Q4M2N7P9R0S1T4");
        assert!(read(&b[..30]).unwrap_err().contains("ends early"));
        assert!(read(b"nope").is_err());
    }
}
