//! The station's signed calls (the glass's contract: `docs/STATION-SIGNING.md` in the scry repo).
//!
//! With a signing key the station never sends a key: each call carries `X-Scry-Sign: <number>.<signature>`, made
//! from a one-time number the glass hands out in `X-Scry-Nonce` with every answer. The address a card gets comes
//! back sealed. Everything that decides is here, host-tested; `src/net/scry_client.rs` only moves the bytes.
//!
//! The answers themselves are not signed, so every field read here may have been changed on the way.

use core::fmt::{self, Write};

use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;

use crate::{usable_url, URL_CAP};

const NONCE_LEN: usize = 56;
const KEY_LEN: usize = 64;
const MARK_LEN: usize = 32;
const PAD_BLOCK: usize = 32;
// The pad's block number is written as one decimal digit.
const _: () = assert!(URL_CAP <= 10 * PAD_BLOCK);

const fn lower_hex(b: &[u8]) -> bool {
    let mut i = 0;
    while i < b.len() {
        if !matches!(b[i], b'0'..=b'9' | b'a'..=b'f') {
            return false;
        }
        i += 1;
    }
    true
}

/// How this station proves itself. One or the other, never both in one build.
#[derive(Clone, Copy)]
pub enum Auth<'a> {
    /// The old way: the key itself, as `?k=`, readable by anyone on the network.
    Token(&'a str),
    /// Signed calls. The 64 hex characters are the key, as text.
    Sign(&'a str),
}

impl Auth<'_> {
    /// The mode as a fixed mark. The firmware prints it at boot, so it is in the image, where `tools/build-s3.sh`
    /// reads it. It holds no part of a key.
    pub const fn mark(&self) -> &'static str {
        match self {
            Auth::Sign(_) => "SCRYAUTH:signed|",
            Auth::Token(t) if t.is_empty() => "SCRYAUTH:no-key|",
            Auth::Token(_) => "SCRYAUTH:clear-token|",
        }
    }
}

/// True for a signing key: 64 lowercase hex characters.
pub const fn valid_key(k: &str) -> bool {
    k.len() == KEY_LEN && lower_hex(k.as_bytes())
}

/// Pick the mode from the build environment (`SCRY_SIGN_KEY`, `SCRY_TOKEN`). Used in a `const`: a malformed
/// signing key, an empty one too, stops the build. It never falls back to sending the old key, and when a
/// signing key is set the old one is not compiled in.
pub const fn auth_from_env(sign_key: Option<&'static str>, token: Option<&'static str>) -> Auth<'static> {
    match (sign_key, token) {
        (Some(k), _) => {
            assert!(valid_key(k), "bad SCRY_SIGN_KEY in the build environment (need 64 lowercase hex characters)");
            Auth::Sign(k)
        }
        (None, Some(t)) => Auth::Token(t),
        (None, None) => Auth::Token(""),
    }
}

/// A number from the glass, good for one call.
#[derive(Clone)]
pub struct Nonce([u8; NONCE_LEN]);

impl Nonce {
    /// Exactly 56 lowercase hex characters. It goes back out in a header, so nothing else may pass.
    pub fn parse(s: &str) -> Option<Self> {
        let b: [u8; NONCE_LEN] = s.as_bytes().try_into().ok()?;
        lower_hex(&b).then_some(Self(b))
    }

    pub fn as_str(&self) -> &str {
        core::str::from_utf8(&self.0).unwrap_or("")
    }
}

fn mac(key: &str, parts: &[&[u8]]) -> Hmac<Sha256> {
    // HMAC takes a key of any length, so this cannot fail.
    let mut m = <Hmac<Sha256> as KeyInit>::new_from_slice(key.as_bytes()).expect("hmac key");
    for p in parts {
        m.update(p);
    }
    m
}

/// The signature of one call, in lowercase hex. `path` is the path exactly as in the request line.
pub fn signature(key: &str, method: &str, path: &str, nonce: &Nonce, body: &str) -> heapless::String<64> {
    let parts: [&[u8]; 9] = [
        b"station", b"\n", method.as_bytes(), b"\n", path.as_bytes(), b"\n", &nonce.0, b"\n", body.as_bytes(),
    ];
    let mut out = heapless::String::new();
    for b in mac(key, &parts).finalize().into_bytes() {
        let _ = write!(out, "{b:02x}");
    }
    out
}

/// The station's calls.
pub enum Call<'a> {
    /// `POST /tap/<uid>`
    Tap(&'a str),
    /// `POST /inscribed/<uid>` with its JSON body
    Inscribed(&'a str, &'a str),
    /// `GET /screen-idle`
    Idle,
    /// `GET /screen/<host>`
    Screen(&'a str),
    /// `GET /screen-unbound/<uid>`
    Unbound(&'a str),
}

/// A path segment that cannot add a line, a query or another segment. The host name in it came from an answer
/// that crossed the network in clear.
fn safe_segment(s: &str) -> bool {
    !s.is_empty()
        && !s.starts_with('.')
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b':' | b'.' | b'_' | b'-'))
}

/// Write one whole HTTP/1.0 request. A signing station with no number yet sends the call unsigned and without a
/// key: the answer is a 403 with a fresh number. An unusable uid or host is an error, and nothing is written.
pub fn write_request(
    out: &mut impl Write,
    auth: Auth,
    call: &Call,
    host: &str,
    nonce: Option<&Nonce>,
) -> fmt::Result {
    let (method, route, arg, body) = match *call {
        Call::Tap(uid) => ("POST", "/tap/", Some(uid), ""),
        Call::Inscribed(uid, body) => ("POST", "/inscribed/", Some(uid), body),
        Call::Idle => ("GET", "/screen-idle", None, ""),
        Call::Screen(h) => ("GET", "/screen/", Some(h), ""),
        Call::Unbound(uid) => ("GET", "/screen-unbound/", Some(uid), ""),
    };
    let mut path: heapless::String<64> = heapless::String::new();
    path.push_str(route).map_err(|_| fmt::Error)?;
    if let Some(a) = arg {
        if !safe_segment(a) {
            return Err(fmt::Error);
        }
        path.push_str(a).map_err(|_| fmt::Error)?;
    }
    match auth {
        Auth::Token(t) => write!(out, "{method} {path}?k={t} HTTP/1.0\r\nHost: {host}\r\n")?,
        Auth::Sign(key) => {
            write!(out, "{method} {path} HTTP/1.0\r\nHost: {host}\r\n")?;
            if let Some(n) = nonce {
                let sig = signature(key, method, &path, n, body);
                write!(out, "X-Scry-Sign: {}.{sig}\r\n", n.as_str())?;
            }
        }
    }
    if !body.is_empty() {
        out.write_str("Content-Type: application/json\r\n")?;
    }
    if method == "POST" {
        write!(out, "Content-Length: {}\r\n", body.len())?;
    }
    write!(out, "Connection: close\r\n\r\n{body}")
}

/// What the station needs from an answer's head.
pub struct Head {
    /// The HTTP status, 0 when the first line is not one.
    pub status: u16,
    /// The next number, when the head has exactly one and it is well formed.
    pub nonce: Option<Nonce>,
}

impl Head {
    /// `head` is everything before the blank line.
    pub fn parse(head: &str) -> Self {
        let mut lines = head.split("\r\n");
        let status = lines.next().and_then(status_of).unwrap_or(0);
        let mut nonce = None;
        let mut seen = 0;
        for line in lines {
            let Some((name, value)) = line.split_once(':') else { continue };
            if name.eq_ignore_ascii_case("X-Scry-Nonce") {
                seen += 1;
                nonce = Nonce::parse(value.trim_matches(' '));
            }
        }
        Head { status, nonce: if seen == 1 { nonce } else { None } }
    }
}

fn status_of(line: &str) -> Option<u16> {
    let rest = line.strip_prefix("HTTP/1.0 ").or_else(|| line.strip_prefix("HTTP/1.1 "))?;
    let code = rest.split(' ').next()?;
    if code.len() != 3 || !code.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    code.parse().ok()
}

/// What to do after an answer.
#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    /// 200: use the answer.
    Done,
    /// Refused with a fresh number: sign the same call again with it.
    SignAgain,
    /// Give up on this call and say why.
    Fail(&'static str),
}

/// `retries` is how many times this call was already signed again. At most one: a second 403 is a wrong key.
pub fn after_answer(auth: Auth, status: u16, fresh_number: bool, retries: u8) -> Step {
    match (auth, status) {
        (_, 200) => Step::Done,
        (Auth::Sign(_), 403) if retries > 0 => Step::Fail("signed call refused twice (wrong SCRY_SIGN_KEY?)"),
        (Auth::Sign(_), 403) if fresh_number => Step::SignAgain,
        (Auth::Sign(_), 403) => Step::Fail("refused without a number (does this glass take signed calls?)"),
        _ => Step::Fail("non-200 (token? unknown host?)"),
    }
}

/// Why a sealed address was not opened.
#[derive(Debug, PartialEq, Eq)]
pub enum SealError {
    /// Not hex, no address in it, or longer than the station writes.
    Malformed,
    /// Not sealed by the glass for this call. Nothing was decrypted.
    BadMark,
    /// The glass sealed something that is not an http(s) address.
    NotAnAddress,
}

impl SealError {
    pub fn label(&self) -> &'static str {
        match self {
            SealError::Malformed => "sealed address malformed",
            SealError::BadMark => "sealed address has a bad mark",
            SealError::NotAnAddress => "sealed address is not a URL",
        }
    }
}

/// Open a sealed address. `nonce` is the number THIS call was signed with. The mark is checked first, in constant
/// time; only then is anything decrypted.
pub fn open_sealed(key: &str, nonce: &Nonce, hex: &str) -> Result<heapless::String<URL_CAP>, SealError> {
    let hex = hex.as_bytes();
    let n = hex.len() / 2;
    let mut buf = [0u8; URL_CAP + MARK_LEN];
    if hex.len() % 2 != 0 || n <= MARK_LEN || n > buf.len() || !lower_hex(hex) {
        return Err(SealError::Malformed);
    }
    let digit = |c: u8| if c <= b'9' { c - b'0' } else { c - b'a' + 10 };
    for (b, pair) in buf.iter_mut().zip(hex.as_chunks::<2>().0) {
        *b = digit(pair[0]) << 4 | digit(pair[1]);
    }
    let (address, mark) = buf[..n].split_at_mut(n - MARK_LEN);
    mac(key, &[b"station-seal-mark\n", &nonce.0, b"\n", address])
        .verify_slice(mark)
        .map_err(|_| SealError::BadMark)?;
    for (i, block) in address.chunks_mut(PAD_BLOCK).enumerate() {
        let pad = mac(key, &[b"station-seal\n", &nonce.0, b"\n", &[b'0' + i as u8], b"\n"]).finalize().into_bytes();
        for (b, p) in block.iter_mut().zip(pad) {
            *b ^= p;
        }
    }
    core::str::from_utf8(address).ok().and_then(usable_url).ok_or(SealError::NotAnAddress)
}

/// The card address in a `/tap` answer.
#[derive(Debug, PartialEq, Eq)]
pub enum TapAddress {
    /// This tap bound nothing.
    None,
    /// Write this onto the tag.
    Write(heapless::String<URL_CAP>),
    /// There was one, and it must not be written. Report `ok: false` with the reason.
    Refused(&'static str),
}

/// The text after `"name":`, or `None` when there is no such field or it is `null`. A string VALUE that happens
/// to equal the name is not the field.
fn field<'a>(body: &'a str, quoted_name: &str) -> Option<&'a str> {
    for (at, m) in body.match_indices(quoted_name) {
        if let Some(v) = body[at + m.len()..].trim_start().strip_prefix(':') {
            let v = v.trim_start();
            return if v.starts_with("null") { None } else { Some(v) };
        }
    }
    None
}

/// Peel the card address out of a `/tap` answer. `signed_with` is the number this call was signed with.
///
/// A signing station takes only a sealed address. One in clear can only come from an answer someone changed on
/// the way, so it is refused, never written.
pub fn tap_address(body: &str, auth: Auth, signed_with: Option<&Nonce>) -> TapAddress {
    let key = match auth {
        Auth::Token(_) => {
            return match crate::parse_tap_inscribe(body) {
                Some(u) => TapAddress::Write(u),
                None => TapAddress::None,
            }
        }
        Auth::Sign(key) => key,
    };
    if let Some(v) = field(body, "\"sealed\"") {
        let hex = v.strip_prefix('"').and_then(|r| r.split_once('"')).map(|(hex, _)| hex);
        return match (hex, signed_with) {
            (Some(hex), Some(n)) => match open_sealed(key, n, hex) {
                Ok(u) => TapAddress::Write(u),
                Err(e) => TapAddress::Refused(e.label()),
            },
            _ => TapAddress::Refused(SealError::Malformed.label()),
        };
    }
    match field(body, "\"inscribe\"") {
        Some(_) => TapAddress::Refused("address not sealed"),
        None => TapAddress::None,
    }
}
