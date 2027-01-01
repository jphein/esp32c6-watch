//! smol #540: the scry station's HTTP client — `POST /tap` + the streamed
//! `GET /screen` frame, against scry-glass's station API (labels `ae91b2d`).
//!
//! Contract (measured live by the labels spike, first paint 2026-09-01):
//! - Base: plain HTTP, dotted-quad only (the watch stack has no DNS) — baked
//!   via `SCRY_HOST` ("ip:port", default the proxy host admin leg). The station
//!   joins the ADMIN network: the proxy host has no lab-network leg and iot is firewalled
//!   away from it (labels, measured — not assumed).
//! - Auth: signed calls (`SCRY_SIGN_KEY`, 64 hex; `scry_proto::sign` has the rules
//!   and the tests). No key crosses the network: each call is signed with a
//!   one-time number from the answer before it. Without `SCRY_SIGN_KEY` the build
//!   is a legacy station that sends `?k=<token>` (`SCRY_TOKEN`) in clear.
//! - `POST /tap/<UID>` resolves the uid→host binding server-side, fires the
//!   HA summon webhook + chronicle note, answers `{"host":"routerhost"}` or
//!   `{"host":null,...}` for an unbound sigil.
//! - `GET /screen/<host>` / `GET /screen-unbound/<UID>`: exactly 153,600 B of
//!   RGB565 **big-endian**, row-major, top-left, 320×240 landscape as mounted
//!   — display-ready, no rotation (server bakes any future case rotation).
//!
//! The frame is STREAMED in strips (8 rows = 5,120 B) straight to the caller's
//! blit — a full-frame buffer never exists (the spike measured 2,961 ms per
//! fetch+blit this way; the wire is the cost, the SPI half is noise).

use alloc::{string::String, vec};
use core::cell::RefCell;

use embassy_net::{tcp::TcpSocket, Stack};
use embassy_sync::blocking_mutex::{raw::CriticalSectionRawMutex, Mutex};
use embassy_time::{with_timeout, Duration};
use esp_println::println;
use scry_proto::sign::{self, after_answer, Auth, Call, Head, Nonce, Step, TapAddress};

/// Station API endpoint, "ip:port". The proxy host's ADMIN leg — see the module doc.
pub const HOST: &str = match option_env!("SCRY_HOST") {
    Some(h) => h,
    None => "192.0.2.10:7787",
};
/// Signed calls or the legacy token, from the build environment. In a `const`, so
/// a malformed `SCRY_SIGN_KEY` stops the build; it never falls back to the token.
/// Neither set = unauthenticated build; the server refuses, the honest failure.
const AUTH: Auth<'static> =
    sign::auth_from_env(option_env!("SCRY_SIGN_KEY"), option_env!("SCRY_TOKEN"));

/// Which of them this image is, for the boot log and `tools/build-s3.sh`.
pub const AUTH_MARK: &str = AUTH.mark();

/// The newest number the glass handed out. Taken, not copied: each signs one call.
static NEXT_NUMBER: Mutex<CriticalSectionRawMutex, RefCell<Option<Nonce>>> =
    Mutex::new(RefCell::new(None));

/// Panel geometry — the contract's, restated where the strip math lives.
pub const FRAME_W: usize = 320;
pub const FRAME_H: usize = 240;
/// Rows per streamed strip. 8 rows = 5,120 B — the spike's proven granularity.
pub const STRIP_ROWS: usize = 8;
const STRIP_BYTES: usize = FRAME_W * STRIP_ROWS * 2;
const FRAME_BYTES: usize = FRAME_W * FRAME_H * 2;

/// Longest host name accepted from `/tap` — the tested parser's bound.
pub use scry_proto::HOST_CAP;

const CONNECT_TIMEOUT: Duration = Duration::from_secs(4);
/// Per-read inactivity budget. The spike's whole frame is ~3 s; a socket
/// quiet for this long is dead, not slow.
const STALL_TIMEOUT: Duration = Duration::from_secs(8);

pub enum TapOutcome {
    /// The sigil is bound: paint `/screen/<host>`. `inscribe` is set on the
    /// tap that consumed an imbue: the card's URL, for the station to write
    /// onto the tag while it is still on the pad (the inscribe rite), or the
    /// reason it must not.
    Bound {
        host: heapless::String<HOST_CAP>,
        inscribe: TapAddress,
    },
    /// Unbound sigil: paint `/screen-unbound/<uid>` once.
    Unbound,
    Failed(&'static str),
}

fn endpoint() -> Option<(embassy_net::Ipv4Address, u16)> {
    crate::net::mqtt_ha::parse_broker(HOST)
}

/// One request, and the number it was signed with. On the heap: this runs inside
/// main's loop, and a buffer here would count against its stack floor (#59).
fn request(call: &Call<'_>) -> Result<(String, Option<Nonce>), &'static str> {
    let number = match AUTH {
        Auth::Sign(_) => NEXT_NUMBER.lock(|n| n.borrow_mut().take()),
        Auth::Token(_) => None,
    };
    let mut req = String::with_capacity(512);
    sign::write_request(&mut req, AUTH, call, HOST, number.as_ref())
        .map_err(|_| "unusable uid or host name")?;
    Ok((req, number))
}

/// Keep the number this answer brought, and decide what happens next.
fn learn(head: &[u8], retries: u8) -> Step {
    let head = Head::parse(core::str::from_utf8(head).unwrap_or(""));
    let fresh = head.nonce.is_some();
    if fresh {
        NEXT_NUMBER.lock(|n| *n.borrow_mut() = head.nonce);
    }
    let step = after_answer(AUTH, head.status, fresh, retries);
    if let Step::Fail(why) = &step {
        println!("[SCRY] glass answered {}: {why}", head.status);
    }
    step
}

fn head_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n")
}

async fn write_all(socket: &mut TcpSocket<'_>, mut b: &[u8]) -> Result<(), &'static str> {
    while !b.is_empty() {
        match socket.write(b).await {
            Ok(0) | Err(_) => return Err("write failed"),
            Ok(n) => b = &b[n..],
        }
    }
    Ok(())
}

/// Send one request and read the whole answer, up to `buf`'s length.
async fn send(stack: Stack<'static>, req: &str, buf: &mut [u8]) -> Result<usize, &'static str> {
    let (ip, port) = endpoint().ok_or("bad SCRY_HOST (want ip:port)")?;
    let mut rx = vec![0u8; 1024];
    let mut tx = vec![0u8; 512];
    let mut socket = TcpSocket::new(stack, &mut rx, &mut tx);
    socket.set_timeout(Some(STALL_TIMEOUT));
    match with_timeout(CONNECT_TIMEOUT, socket.connect((ip, port))).await {
        Ok(Ok(())) => {}
        Ok(Err(_)) => return Err("connect refused"),
        Err(_) => return Err("connect timeout"),
    }
    write_all(&mut socket, req.as_bytes()).await?;
    let mut n = 0usize;
    while n < buf.len() {
        match socket.read(&mut buf[n..]).await {
            Ok(0) | Err(_) => break, // whatever arrived is what we parse
            Ok(m) => n += m,
        }
    }
    socket.abort();
    Ok(n)
}

/// One short call (`/tap`, `/inscribed`), signed again once if its number ran
/// out. Returns the body and the number the answered call was signed with.
async fn exchange<'b>(
    stack: Stack<'static>,
    call: Call<'_>,
    buf: &'b mut [u8],
) -> Result<(&'b str, Option<Nonce>), &'static str> {
    let mut retries = 0u8;
    let (body, signed_with) = loop {
        let (req, number) = request(&call)?;
        let n = send(stack, &req, buf).await?;
        let head = head_end(&buf[..n]).ok_or("no answer head")?;
        match learn(&buf[..head], retries) {
            Step::Done => break (head + 4..n, number),
            Step::SignAgain => retries += 1,
            Step::Fail(why) => return Err(why),
        }
    };
    let body = core::str::from_utf8(&buf[body]).map_err(|_| "non-utf8 answer")?;
    Ok((body, signed_with))
}

/// POST the tap. The server does the uid→host mapping, the HA summon and the
/// chronicle note — firmware stays dumb (#540's ruling, HTTP-as-the-path).
pub async fn post_tap(stack: Stack<'static>, uid: &str) -> TapOutcome {
    let mut buf = vec![0u8; 1024];
    let (body, signed_with) = match exchange(stack, Call::Tap(uid), &mut buf).await {
        Ok(r) => r,
        Err(e) => return TapOutcome::Failed(e),
    };
    // Peel the host field with the host-TESTED parser (scry-proto): bound /
    // unbound / rejected, adversarial against a truncated or malformed body.
    match scry_proto::parse_tap_host(body) {
        scry_proto::TapHost::Bound(h) => TapOutcome::Bound {
            host: h,
            inscribe: sign::tap_address(body, AUTH, signed_with.as_ref()),
        },
        scry_proto::TapHost::Unbound => TapOutcome::Unbound,
        scry_proto::TapHost::Rejected(why) => {
            println!("[SCRY] tap response rejected: {why}");
            TapOutcome::Failed("tap: unreadable host field")
        }
    }
}

/// Report the inscribe verdict (`POST /inscribed/<uid>`) so the glass shows
/// it on the IMBUED face and the host's chronicle keeps it. Best-effort: a
/// lost report changes nothing on the card.
pub async fn post_inscribed(
    stack: Stack<'static>,
    uid: &str,
    verdict: Result<u8, &str>,
) -> Result<(), &'static str> {
    let body = match verdict {
        Ok(pages) => alloc::format!("{{\"ok\":true,\"pages\":{pages}}}"),
        Err(why) => alloc::format!("{{\"ok\":false,\"why\":\"{why}\"}}"),
    };
    let mut buf = vec![0u8; 1024];
    exchange(stack, Call::Inscribed(uid, &body), &mut buf).await.map(|_| ())
}

/// Stream the station's resting face (`/screen-idle`, contract v4: gradient
/// void + orb + "TAP A DEVICE CARD HERE" + clock footer — 812 ms measured).
/// Same wire shape as [`fetch_screen`]; separate route, same streaming.
pub async fn fetch_idle(
    stack: Stack<'static>,
    blit: &mut dyn FnMut(u16, u16, &[u8]),
) -> Result<(), &'static str> {
    fetch_frame(stack, Call::Idle, blit).await
}

/// Stream one status frame, handing each 8-row strip (big-endian RGB565
/// bytes, display-ready) to `blit(y0, rows, bytes)`. `host` = `Some(name)`
/// for `/screen/<name>`, `None` for `/screen-unbound/<uid>`.
///
/// The body loop AWAITS the socket — under embassy that yield is what keeps
/// the esp-rtos WiFi task fed (the spike's hand-polled smoltcp loop starved
/// it and read 32 rows in 8 s; lesson inherited, not relearned).
pub async fn fetch_screen(
    stack: Stack<'static>,
    host: Option<&str>,
    uid: &str,
    blit: &mut dyn FnMut(u16, u16, &[u8]),
) -> Result<(), &'static str> {
    let call = match host {
        Some(h) => Call::Screen(h),
        None => Call::Unbound(uid),
    };
    fetch_frame(stack, call, blit).await
}

/// One frame, signed again once if its number ran out. Nothing is blitted from a
/// refused call.
async fn fetch_frame(
    stack: Stack<'static>,
    call: Call<'_>,
    blit: &mut dyn FnMut(u16, u16, &[u8]),
) -> Result<(), &'static str> {
    let mut retries = 0u8;
    while !fetch_once(stack, &call, retries, blit).await? {
        retries += 1;
    }
    Ok(())
}

/// `Ok(true)`: the frame is on the glass. `Ok(false)`: refused with a fresh
/// number, sign again.
async fn fetch_once(
    stack: Stack<'static>,
    call: &Call<'_>,
    retries: u8,
    blit: &mut dyn FnMut(u16, u16, &[u8]),
) -> Result<bool, &'static str> {
    let (ip, port) = endpoint().ok_or("bad SCRY_HOST (want ip:port)")?;
    let (req, _) = request(call)?;
    // Heap, not stack: this future is awaited INLINE in main's loop, so a
    // stack buffer here counts against main's #59 stack floor — and 8 KiB RX
    // + a strip blew it (68,604 < 71,680, boot-loop). The watch has a heap;
    // these are transient per-fetch. 8 KiB RX: the spike measured per-strip
    // stalls with a small window.
    let mut rx = vec![0u8; 8192];
    let mut tx = vec![0u8; 512];
    let mut socket = TcpSocket::new(stack, &mut rx, &mut tx);
    socket.set_timeout(Some(STALL_TIMEOUT));
    match with_timeout(CONNECT_TIMEOUT, socket.connect((ip, port))).await {
        Ok(Ok(())) => {}
        Ok(Err(_)) => return Err("screen: connect refused"),
        Err(_) => return Err("screen: connect timeout"),
    }
    write_all(&mut socket, req.as_bytes()).await?;

    // --- Skip the response head (status + headers), keeping body remainder --
    let mut head = [0u8; 1024];
    let mut head_n = 0usize;
    let body_start;
    loop {
        if head_n == head.len() {
            return Err("screen: header too large");
        }
        let n = match socket.read(&mut head[head_n..]).await {
            Ok(0) => return Err("screen: closed in header"),
            Ok(n) => n,
            Err(_) => return Err("screen: read failed in header"),
        };
        head_n += n;
        if let Some(pos) = head_end(&head[..head_n]) {
            body_start = pos + 4;
            break;
        }
    }
    match learn(&head[..body_start - 4], retries) {
        Step::Done => {}
        Step::SignAgain => {
            socket.abort();
            return Ok(false);
        }
        Step::Fail(why) => return Err(why),
    }

    // --- Stream exactly FRAME_BYTES, strip by strip ------------------------
    let mut strip = vec![0u8; STRIP_BYTES]; // heap — see the rx note above
    let mut strip_n = 0usize;
    let mut total = 0usize;
    let mut y: u16 = 0;
    // Body bytes that arrived glued to the header.
    let mut carry = &head[body_start..head_n];
    while total < FRAME_BYTES {
        let n = if !carry.is_empty() {
            let n = carry.len().min(STRIP_BYTES - strip_n);
            strip[strip_n..strip_n + n].copy_from_slice(&carry[..n]);
            carry = &carry[n..];
            n
        } else {
            match socket.read(&mut strip[strip_n..]).await {
                Ok(0) => return Err("screen: closed mid-frame"),
                Ok(n) => n,
                Err(_) => return Err("screen: stalled mid-frame"),
            }
        };
        strip_n += n;
        total += n;
        if strip_n == STRIP_BYTES {
            blit(y, STRIP_ROWS as u16, &strip);
            y += STRIP_ROWS as u16;
            strip_n = 0;
        }
    }
    socket.abort();
    // FRAME_BYTES is an exact multiple of STRIP_BYTES (240 / 8 = 30), so a
    // leftover partial strip means the math above broke, not the server.
    debug_assert_eq!(strip_n, 0);
    Ok(true)
}
