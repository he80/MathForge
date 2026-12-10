//! Attached mode (BLUEPRINT §1.6): the MCP server works on the page open in the running app
//! instead of a file. The app connects to a WebSocket on 127.0.0.1 with the token the server
//! prints; for each tool call the server asks it for the page (`get`: the `.lemma` file, base64)
//! and, after a change, sends the changed file back (`set`). The app applies the difference as
//! one undoable step, so every region the client wrote is an AI draft the user accepts or
//! rejects in the review queue.
//!
//! No dependencies: the WebSocket handshake (SHA-1, base64) and framing are written out here.
//! Only text frames are used; the client masks its frames, the server does not (RFC 6455).

use std::io::{self, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::{Value, json};

/// How long the app has to answer a request.
pub const ANSWER_TIMEOUT: Duration = Duration::from_secs(10);
/// The largest message accepted (a page with pictures can be large).
const MAX_MESSAGE: usize = 64 << 20;
const GUID: &str = "258EAFA5-E914-47DA-95CA-C5AB0DC85B11";

/// The server's end of the link to the app.
pub struct Link {
    port: u16,
    token: String,
    conn: Arc<Mutex<Option<TcpStream>>>,
    next: AtomicU64,
}

impl Link {
    /// Listens on 127.0.0.1:`port` (0: any free port) for the app. A new connection with the
    /// right token replaces the one before.
    pub fn listen(port: u16) -> io::Result<Link> {
        let listener = TcpListener::bind(("127.0.0.1", port))?;
        let port = listener.local_addr()?.port();
        // The random part of a ULID: 80 bits.
        let token = lemma_format::new_id()[10..].to_ascii_lowercase();
        let conn = Arc::new(Mutex::new(None));
        let (shared, expected) = (Arc::clone(&conn), token.clone());
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                if let Ok(s) = handshake(stream, &expected)
                    && let Ok(mut slot) = shared.lock()
                {
                    *slot = Some(s);
                }
            }
        });
        Ok(Link {
            port,
            token,
            conn,
            next: AtomicU64::new(0),
        })
    }

    /// What the user pastes into the app.
    pub fn url(&self) -> String {
        format!("ws://127.0.0.1:{}/?token={}", self.port, self.token)
    }

    /// Whether the app is connected (as far as the server knows).
    pub fn connected(&self) -> bool {
        self.conn.lock().is_ok_and(|c| c.is_some())
    }

    /// Waits up to `timeout` for the app to connect.
    pub fn wait(&self, timeout: Duration) -> bool {
        let start = Instant::now();
        while !self.connected() {
            if start.elapsed() > timeout {
                return false;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        true
    }

    /// The page open in the app, as `.lemma` bytes.
    pub fn get(&self) -> Result<Vec<u8>, String> {
        let reply = self.ask(json!({ "op": "get" }))?;
        let file = reply
            .get("file")
            .and_then(Value::as_str)
            .ok_or("the app sent no page")?;
        base64_decode(file).ok_or_else(|| "the app sent a page that is not base64".into())
    }

    /// Puts the changed page back; the app applies the difference as one undoable step.
    pub fn set(&self, bytes: &[u8]) -> Result<(), String> {
        self.ask(json!({ "op": "set", "file": base64_encode(bytes) }))
            .map(|_| ())
    }

    fn ask(&self, mut msg: Value) -> Result<Value, String> {
        let id = self.next.fetch_add(1, Ordering::Relaxed) + 1;
        msg["id"] = json!(id);
        let mut slot = self.conn.lock().map_err(|_| "the link to the app broke")?;
        let Some(s) = slot.as_mut() else {
            return Err(format!(
                "MathForge is not connected: in the app, choose File ▾ Connect AI client… and paste {}",
                self.url()
            ));
        };
        let answer = (|| -> io::Result<Value> {
            s.set_read_timeout(Some(ANSWER_TIMEOUT))?;
            s.set_write_timeout(Some(ANSWER_TIMEOUT))?;
            write_frame(s, 1, msg.to_string().as_bytes(), None)?;
            loop {
                let text = read_message(s)?;
                if let Ok(v) = serde_json::from_str::<Value>(&text)
                    && v.get("id").and_then(Value::as_u64) == Some(id)
                {
                    return Ok(v);
                }
            }
        })();
        match answer {
            Ok(v) => match v.get("error").and_then(Value::as_str) {
                Some(e) => Err(format!("the app did not take it: {e}")),
                None => Ok(v),
            },
            Err(e) => {
                // A half-read frame cannot be resumed: drop the connection.
                *slot = None;
                Err(format!(
                    "the app stopped answering ({e}); connect it again with {}",
                    self.url()
                ))
            }
        }
    }
}

/// The server side of the opening handshake: a `GET` with the token and a WebSocket key.
fn handshake(mut s: TcpStream, token: &str) -> io::Result<TcpStream> {
    s.set_read_timeout(Some(Duration::from_secs(5)))?;
    let mut head = Vec::new();
    let mut byte = [0u8; 1];
    while !head.ends_with(b"\r\n\r\n") {
        if head.len() > 16 * 1024 {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "header too long",
            ));
        }
        s.read_exact(&mut byte)?;
        head.push(byte[0]);
    }
    let head = String::from_utf8_lossy(&head);
    let mut lines = head.split("\r\n");
    let target = lines.next().unwrap_or("").split(' ').nth(1).unwrap_or("");
    let given = target
        .split_once('?')
        .map_or("", |(_, q)| q)
        .split('&')
        .find_map(|kv| kv.strip_prefix("token="));
    let key = lines.find_map(|l| {
        let (k, v) = l.split_once(':')?;
        k.trim()
            .eq_ignore_ascii_case("sec-websocket-key")
            .then(|| v.trim().to_string())
    });
    match (given == Some(token), key) {
        (true, Some(key)) => {
            let accept = base64_encode(&sha1(format!("{key}{GUID}").as_bytes()));
            s.write_all(
                format!(
                    "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\n\r\n"
                )
                .as_bytes(),
            )?;
            Ok(s)
        }
        _ => {
            let _ = s.write_all(
                b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
            );
            Err(io::Error::new(io::ErrorKind::PermissionDenied, "bad token"))
        }
    }
}

/// Writes one frame (FIN set); `mask` for a client's frames.
pub fn write_frame(
    s: &mut impl Write,
    opcode: u8,
    payload: &[u8],
    mask: Option<[u8; 4]>,
) -> io::Result<()> {
    write_fragment(s, opcode, true, payload, mask)
}

/// Writes one frame of a message: the first has the opcode, the rest 0 (continuation); `fin`
/// on the last.
pub fn write_fragment(
    s: &mut impl Write,
    opcode: u8,
    fin: bool,
    payload: &[u8],
    mask: Option<[u8; 4]>,
) -> io::Result<()> {
    let mut out = vec![if fin { 0x80 } else { 0 } | opcode];
    let bit = if mask.is_some() { 0x80 } else { 0 };
    match payload.len() {
        n if n < 126 => out.push(bit | n as u8),
        n if n <= 0xFFFF => {
            out.push(bit | 126);
            out.extend_from_slice(&(n as u16).to_be_bytes());
        }
        n => {
            out.push(bit | 127);
            out.extend_from_slice(&(n as u64).to_be_bytes());
        }
    }
    match mask {
        Some(m) => {
            out.extend_from_slice(&m);
            out.extend(payload.iter().enumerate().map(|(i, b)| b ^ m[i % 4]));
        }
        None => out.extend_from_slice(payload),
    }
    s.write_all(&out)?;
    s.flush()
}

/// Reads one frame: FIN, opcode and the payload, unmasked.
pub fn read_frame(s: &mut impl Read) -> io::Result<(bool, u8, Vec<u8>)> {
    let mut h = [0u8; 2];
    s.read_exact(&mut h)?;
    let mut len = u64::from(h[1] & 0x7F);
    if len == 126 {
        let mut b = [0u8; 2];
        s.read_exact(&mut b)?;
        len = u64::from(u16::from_be_bytes(b));
    } else if len == 127 {
        let mut b = [0u8; 8];
        s.read_exact(&mut b)?;
        len = u64::from_be_bytes(b);
    }
    if len > MAX_MESSAGE as u64 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "message too large",
        ));
    }
    let mask = if h[1] & 0x80 != 0 {
        let mut m = [0u8; 4];
        s.read_exact(&mut m)?;
        Some(m)
    } else {
        None
    };
    let mut payload = vec![0u8; len as usize];
    s.read_exact(&mut payload)?;
    if let Some(m) = mask {
        for (i, b) in payload.iter_mut().enumerate() {
            *b ^= m[i % 4];
        }
    }
    Ok((h[0] & 0x80 != 0, h[0] & 0x0F, payload))
}

/// Reads one text message (joining continuation frames), answering pings on the way.
pub fn read_message(s: &mut TcpStream) -> io::Result<String> {
    let mut message = Vec::new();
    loop {
        let (fin, opcode, payload) = read_frame(s)?;
        match opcode {
            0x8 => {
                let _ = write_frame(s, 0x8, &[], None);
                return Err(io::Error::new(
                    io::ErrorKind::ConnectionAborted,
                    "the app closed the link",
                ));
            }
            0x9 => write_frame(s, 0xA, &payload, None)?,
            0xA => {}
            _ => {
                message.extend_from_slice(&payload);
                if message.len() > MAX_MESSAGE {
                    return Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "message too large",
                    ));
                }
                if fin {
                    return String::from_utf8(message)
                        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "not UTF-8"));
                }
            }
        }
    }
}

/// SHA-1 (FIPS 180-4), for the handshake only.
pub fn sha1(data: &[u8]) -> [u8; 20] {
    let mut h: [u32; 5] = [0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0];
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&((data.len() as u64) * 8).to_be_bytes());
    for chunk in msg.chunks(64) {
        let mut w = [0u32; 80];
        for (i, word) in chunk.chunks(4).enumerate() {
            w[i] = u32::from_be_bytes([word[0], word[1], word[2], word[3]]);
        }
        for i in 16..80 {
            w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = h;
        for (i, wi) in w.iter().enumerate() {
            let (f, k) = match i {
                0..=19 => ((b & c) | (!b & d), 0x5A827999),
                20..=39 => (b ^ c ^ d, 0x6ED9EBA1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1BBCDC),
                _ => (b ^ c ^ d, 0xCA62C1D6),
            };
            let t = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(*wi);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = t;
        }
        for (x, y) in h.iter_mut().zip([a, b, c, d, e]) {
            *x = x.wrapping_add(y);
        }
    }
    let mut out = [0u8; 20];
    for (i, x) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&x.to_be_bytes());
    }
    out
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// Standard base64 with padding.
pub fn base64_encode(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let n = (u32::from(chunk[0]) << 16)
            | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8)
            | u32::from(*chunk.get(2).unwrap_or(&0));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(B64[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// The bytes of standard base64 (padding optional); `None` for other characters.
pub fn base64_decode(text: &str) -> Option<Vec<u8>> {
    let text = text.trim_end_matches('=');
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0);
    for c in text.bytes() {
        let v = B64.iter().position(|&b| b == c)? as u32;
        acc = (acc << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha1_and_base64() {
        let hex: String = sha1(b"abc").iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(hex, "a9993e364706816aba3e25717850c26c9cd0d89d");
        // RFC 6455 §1.3's example.
        let accept = base64_encode(&sha1(format!("dGhlIHNhbXBsZSBub25jZQ=={GUID}").as_bytes()));
        assert_eq!(accept, "s3pPLMBiTxaQ9kYGzzhZRbK+xOo=");
        for s in ["", "f", "fo", "foo", "foob", "fooba", "foobar"] {
            assert_eq!(
                base64_decode(&base64_encode(s.as_bytes())).unwrap(),
                s.as_bytes()
            );
        }
        assert_eq!(base64_encode(b"foobar"), "Zm9vYmFy");
        assert_eq!(base64_encode(b"fo"), "Zm8=");
    }

    #[test]
    fn a_wrong_token_is_refused() {
        let link = Link::listen(0).unwrap();
        let mut s = TcpStream::connect(("127.0.0.1", link.port)).unwrap();
        s.write_all(b"GET /?token=nope HTTP/1.1\r\nSec-WebSocket-Key: x\r\n\r\n")
            .unwrap();
        let mut reply = String::new();
        let _ = s.read_to_string(&mut reply);
        assert!(reply.starts_with("HTTP/1.1 403"), "{reply}");
        assert!(!link.connected());
        assert!(link.get().unwrap_err().contains("not connected"));
    }
}
