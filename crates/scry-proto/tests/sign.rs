//! The signed half of the station protocol, against the glass's contract (STATION-SIGNING.md in the scry repo).
//! Every expected value was made outside this crate (the contract's worked example, or Python's `hmac`). The key
//! is the contract's published example, made from the text "test-secret-not-real". It opens nothing.
use scry_proto::sign::*;
use scry_proto::{parse_tap_host, TapHost};

const KEY: &str = "092f2f382c5a2ac076440c0379abebd1f2b661cdb95c848631e4c30626458e54"; // gitleaks:allow (published example)
const NUM: &str = "0000002a00112233445566778899aabbccddeeff00112233445566ff"; // gitleaks:allow (published example)
const UID: &str = "04:77:C8:BD:CC:2A:81";
const SEALED: &str = "83626dd01d075f3e23c68c989d116c036d3df1362711b36ba2a42aa48441e69d97884ae527db704e901244266eb3dfbe0df05c4a7e1bda2c943bc809d63a5d4271a355ae00191e613141";
const SEALED_96: &str = "83626dd01d075f3e23c68c989d116c036d3df136271bb363a8a025fa8e1db7cdc4da1fb1708d29169011a7a54692472c92cd84c821f84489fe12c40f88e61e28d2c3aeb693785f31e64e905001e37db1a0151c0028cb1953dcece5c0080c18f7102f1a593cbbcc178457953814a9e3e69fe7245117e0cc2b8c0765af7aff977a";
const SEALED_97: &str = "83626dd01d075f3e23c68c989d116c036d3df136271bb363a8a025fa8e1db7cdc4da1fb1708d29169011a7a54692472c92cd84c821f84489fe12c40f88e61e28d2c3aeb693785f31e64e905001e37db1a0151c0028cb1953dcece5c0080c18f7dc4ab940eb2da8b983023465a65ff39969f53b6ab3dfaaf38af07e07fc86ce254d";
const SEALED_FTP: &str = "8d62699a4112037222dcd084cb1579126c28b22b84439dc8c5f42bbba1d07b75836e528da6a7033603fce7dfebb20531237f3d07";
const SEALED_NOT_UTF8: &str = "83626dd01d075f3eaf5bc1731ca4f23aa32bb0579032b743f67e3d84ffbe0252e4556e4a4defc57ee20d";

fn num() -> Nonce {
    Nonce::parse(NUM).unwrap()
}

fn wire(auth: Auth, call: &Call, n: Option<&Nonce>) -> String {
    let mut s = String::new();
    write_request(&mut s, auth, call, "192.0.2.10:7787", n).unwrap();
    s
}

// ---- the signature --------------------------------------------------------

#[test]
fn contract_worked_example() {
    let s = signature(KEY, "POST", "/inscribed/04:77:C8:BD:CC:2A:81", &num(), "{\"ok\":true,\"pages\":13}");
    assert_eq!(s.as_str(), "246917cf6e4fc87e06ad79e32c04ec9185b3736711d1ad3fb4902c120f38c946");
}

#[test]
fn empty_body_adds_nothing() {
    let s = signature(KEY, "GET", "/screen-idle", &num(), "");
    assert_eq!(s.as_str(), "b7360e1ea66f328fa7ca953dc32bd8ab12e818b26b9c46626024ff16d5f4c51f");
}

// ---- the request on the wire ----------------------------------------------

#[test]
fn signed_request_exact_bytes() {
    let got = wire(Auth::Sign(KEY), &Call::Inscribed(UID, "{\"ok\":true,\"pages\":13}"), Some(&num()));
    let want = format!(
        "POST /inscribed/{UID} HTTP/1.0\r\nHost: 192.0.2.10:7787\r\nX-Scry-Sign: {NUM}.246917cf6e4fc87e06ad79e32c04ec9185b3736711d1ad3fb4902c120f38c946\r\nContent-Type: application/json\r\nContent-Length: 22\r\nConnection: close\r\n\r\n{{\"ok\":true,\"pages\":13}}"
    );
    assert_eq!(got, want);
}

#[test]
fn a_signing_station_never_sends_a_key() {
    let calls = [Call::Tap(UID), Call::Inscribed(UID, "{}"), Call::Idle, Call::Screen("kaiken"), Call::Unbound(UID)];
    for c in &calls {
        for n in [None, Some(num())] {
            let w = wire(Auth::Sign(KEY), c, n.as_ref());
            assert!(!w.contains("?k=") && !w.contains('?'), "{w}");
            assert!(!w.contains(KEY), "{w}");
            assert_eq!(w.contains("X-Scry-Sign: "), n.is_some(), "{w}");
        }
    }
}

#[test]
fn unsigned_station_requests_are_what_they_were() {
    let a = Auth::Token("tok");
    assert_eq!(wire(a, &Call::Tap(UID), None), format!("POST /tap/{UID}?k=tok HTTP/1.0\r\nHost: 192.0.2.10:7787\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"));
    assert_eq!(wire(a, &Call::Idle, None), "GET /screen-idle?k=tok HTTP/1.0\r\nHost: 192.0.2.10:7787\r\nConnection: close\r\n\r\n");
    assert_eq!(wire(a, &Call::Screen("kaiken"), None), "GET /screen/kaiken?k=tok HTTP/1.0\r\nHost: 192.0.2.10:7787\r\nConnection: close\r\n\r\n");
    assert_eq!(wire(a, &Call::Unbound(UID), None), format!("GET /screen-unbound/{UID}?k=tok HTTP/1.0\r\nHost: 192.0.2.10:7787\r\nConnection: close\r\n\r\n"));
    assert_eq!(wire(a, &Call::Inscribed(UID, "{}"), Some(&num())), format!("POST /inscribed/{UID}?k=tok HTTP/1.0\r\nHost: 192.0.2.10:7787\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{{}}"));
}

#[test]
fn a_host_name_from_the_wire_cannot_shape_the_request() {
    // The host comes from an answer that crossed the network in clear. It must not add a line, a query or a path.
    for bad in ["", "a b", "a\r\nX: y", "a\nb", "a?k=1", "a/../tap", "..", ".x", "a#b", "a%20b", "caf\u{e9}"] {
        for auth in [Auth::Sign(KEY), Auth::Token("tok")] {
            let mut s = String::new();
            assert!(write_request(&mut s, auth, &Call::Screen(bad), "h", Some(&num())).is_err(), "{bad:?}");
            assert!(s.is_empty(), "{bad:?} wrote {s:?}");
        }
    }
    for good in ["kaiken", "host-1", "a_b", "a.b"] {
        assert!(write_request(&mut String::new(), Auth::Sign(KEY), &Call::Screen(good), "h", None).is_ok());
    }
}

// ---- the answer's head ----------------------------------------------------

#[test]
fn head_status_and_number() {
    let h = Head::parse(&format!("HTTP/1.0 403 Forbidden\r\nServer: x\r\nX-Scry-Nonce: {NUM}\r\nContent-Length: 3"));
    assert_eq!((h.status, h.nonce.as_ref().map(|n| n.as_str())), (403, Some(NUM)));
    let h = Head::parse(&format!("HTTP/1.1 200 OK\r\nx-scry-nonce:{NUM}"));
    assert_eq!((h.status, h.nonce.is_some()), (200, true));
}

#[test]
fn head_refuses_what_is_not_a_number_or_a_status() {
    let up = NUM.to_uppercase();
    for bad in ["", "12", &NUM[1..], &format!("{NUM}0"), &up, &format!("{} ", &NUM[1..]), &NUM.replace('a', "g")] {
        assert!(Head::parse(&format!("HTTP/1.0 200 OK\r\nX-Scry-Nonce: {bad}")).nonce.is_none(), "{bad:?}");
    }
    // Two numbers: one was added on the way. Neither is used.
    assert!(Head::parse(&format!("HTTP/1.0 200 OK\r\nX-Scry-Nonce: {NUM}\r\nX-Scry-Nonce: {NUM}")).nonce.is_none());
    // A number in the status line or in another header is not one.
    assert!(Head::parse(&format!("HTTP/1.0 200 X-Scry-Nonce: {NUM}\r\nX-Other: X-Scry-Nonce: {NUM}")).nonce.is_none());
    assert!(Head::parse(&format!("HTTP/1.0 200 OK\r\nOld-X-Scry-Nonce: {NUM}")).nonce.is_none());
    for bad in ["", "HTTP/1.0", "HTTP/1.0 ", "HTTP/1.0 20", "HTTP/1.0 2000 x", "HTTP/2 200 OK", "HTTP/1.0 +20 x", "x HTTP/1.0 200 OK"] {
        assert_eq!(Head::parse(bad).status, 0, "{bad:?}");
    }
    assert_eq!(Head::parse("HTTP/1.0 200").status, 200);
}

// ---- one retry, never a loop ----------------------------------------------

#[test]
fn a_signing_station_signs_again_once() {
    let s = Auth::Sign(KEY);
    assert_eq!(after_answer(s, 200, true, 0), Step::Done);
    assert_eq!(after_answer(s, 200, false, 1), Step::Done);
    assert_eq!(after_answer(s, 403, true, 0), Step::SignAgain);
    assert!(matches!(after_answer(s, 403, true, 1), Step::Fail(w) if w.contains("SCRY_SIGN_KEY")));
    assert!(matches!(after_answer(s, 403, true, 200), Step::Fail(_)));
    assert!(matches!(after_answer(s, 403, false, 0), Step::Fail(_)));
    for other in [0, 401, 404, 411, 413, 500] {
        assert!(matches!(after_answer(s, other, true, 0), Step::Fail(_)), "{other}");
    }
}

#[test]
fn an_unsigned_station_does_not_retry() {
    assert_eq!(after_answer(Auth::Token("t"), 200, true, 0), Step::Done);
    assert!(matches!(after_answer(Auth::Token("t"), 403, true, 0), Step::Fail(_)));
}

// ---- the card's address ---------------------------------------------------

fn tap(field: &str, value: &str) -> String {
    format!("{{\"host\": \"kaiken\", \"imbued\": true, \"{field}\": \"{value}\"}}")
}

fn write(a: TapAddress) -> Option<String> {
    match a {
        TapAddress::Write(u) => Some(u.as_str().to_string()),
        _ => None,
    }
}

#[test]
fn sealed_address_opens() {
    let n = num();
    let got = tap_address(&tap("sealed", SEALED), Auth::Sign(KEY), Some(&n));
    assert_eq!(write(got).as_deref(), Some("https://scry.example/kaiken?k=0123456789ab"));
    // Three pad blocks, and the longest address the station writes.
    let got = write(tap_address(&tap("sealed", SEALED_96), Auth::Sign(KEY), Some(&n))).unwrap();
    assert_eq!(got, format!("https://scry.example/{}", "a".repeat(75)));
}

#[test]
fn a_signing_station_refuses_a_clear_address() {
    let clear = tap("inscribe", "https://evil.example/x");
    for n in [None, Some(num())] {
        assert!(matches!(tap_address(&clear, Auth::Sign(KEY), n.as_ref()), TapAddress::Refused(_)));
        for spaced in ["{\"inscribe\" : \"https://evil.example/x\"}", "{\"inscribe\":5}", "{\"inscribe\"\n:\"https://evil.example\"}"] {
            assert!(matches!(tap_address(spaced, Auth::Sign(KEY), n.as_ref()), TapAddress::Refused(_)), "{spaced}");
        }
    }
    // A bad seal beside a clear address does not fall back to the clear one; a good seal wins over it.
    let n = num();
    let both = |s: &str| format!("{{\"inscribe\":\"https://evil.example/x\",\"sealed\":\"{s}\"}}");
    assert!(matches!(tap_address(&both("00"), Auth::Sign(KEY), Some(&n)), TapAddress::Refused(_)));
    assert_eq!(write(tap_address(&both(SEALED), Auth::Sign(KEY), Some(&n))).as_deref(), Some("https://scry.example/kaiken?k=0123456789ab"));
}

#[test]
fn every_changed_bit_is_refused_at_the_mark() {
    let n = num();
    assert!(open_sealed(KEY, &n, SEALED).is_ok());
    for i in 0..SEALED.len() {
        for bit in 0..4 {
            let mut b = SEALED.as_bytes().to_vec();
            let v = (b[i] as char).to_digit(16).unwrap() ^ (1 << bit);
            b[i] = char::from_digit(v, 16).unwrap() as u8;
            let s = String::from_utf8(b).unwrap();
            // Mark FIRST: a changed address is BadMark, never a verdict about what it decrypts to.
            assert_eq!(open_sealed(KEY, &n, &s), Err(SealError::BadMark), "digit {i} bit {bit}");
        }
    }
}

#[test]
fn a_seal_is_bound_to_the_number_and_the_key() {
    let other = Nonce::parse(&NUM.replace("2a", "2b")).unwrap();
    assert_eq!(open_sealed(KEY, &other, SEALED), Err(SealError::BadMark));
    assert_eq!(open_sealed(&KEY.replace("09", "19"), &num(), SEALED), Err(SealError::BadMark));
    // No number was signed with: nothing can be opened, and nothing is written.
    assert!(matches!(tap_address(&tap("sealed", SEALED), Auth::Sign(KEY), None), TapAddress::Refused(_)));
}

#[test]
fn malformed_seals_are_refused_not_panicked() {
    let n = num();
    for cut in 0..SEALED.len() {
        assert!(open_sealed(KEY, &n, &SEALED[..cut]).is_err(), "{cut}");
    }
    assert_eq!(open_sealed(KEY, &n, &SEALED[..SEALED.len() - 1]), Err(SealError::Malformed)); // half a byte
    assert_eq!(open_sealed(KEY, &n, &SEALED[..64]), Err(SealError::Malformed)); // a mark and no address
    assert_eq!(open_sealed(KEY, &n, &SEALED.to_uppercase()), Err(SealError::Malformed));
    assert_eq!(open_sealed(KEY, &n, &SEALED.replace('8', "\u{e9}")), Err(SealError::Malformed));
    assert_eq!(open_sealed(KEY, &n, SEALED_97), Err(SealError::Malformed)); // longer than a tag write
    assert_eq!(open_sealed(KEY, &n, &"0".repeat(4000)), Err(SealError::Malformed));
    assert_eq!(open_sealed(KEY, &n, SEALED_FTP), Err(SealError::NotAnAddress));
    assert_eq!(open_sealed(KEY, &n, SEALED_NOT_UTF8), Err(SealError::NotAnAddress));
    for body in ["{\"sealed\":", "{\"sealed\":\"", &format!("{{\"sealed\":\"{SEALED}"), "{\"sealed\":1}"] {
        assert!(matches!(tap_address(body, Auth::Sign(KEY), Some(&n)), TapAddress::Refused(_)), "{body}");
    }
}

#[test]
fn a_tap_that_binds_nothing_has_no_address() {
    let n = num();
    // The last two are values, not fields: a host may be called "sealed".
    for body in ["{\"host\":\"kaiken\"}", "{\"host\":null}", "", "{\"inscribe\":null}", "{\"sealed\": null}", "{\"host\":\"sealed\"}", "{\"host\":\"inscribe\"}"] {
        assert_eq!(tap_address(body, Auth::Sign(KEY), Some(&n)), TapAddress::None, "{body}");
        assert_eq!(tap_address(body, Auth::Token("t"), None), TapAddress::None, "{body}");
    }
    assert!(matches!(parse_tap_host(&tap("sealed", SEALED)), TapHost::Bound(h) if h.as_str() == "kaiken"));
}

#[test]
fn an_unsigned_station_still_writes_a_clear_address() {
    let got = tap_address(&tap("inscribe", "https://scry.example/kaiken?k=0123456789ab"), Auth::Token("t"), None);
    assert_eq!(write(got).as_deref(), Some("https://scry.example/kaiken?k=0123456789ab"));
    assert_eq!(tap_address(&tap("sealed", SEALED), Auth::Token("t"), None), TapAddress::None);
}

// ---- the key from the build environment -----------------------------------

#[test]
fn the_key_picks_the_mode_and_a_bad_one_never_falls_back() {
    assert!(matches!(auth_from_env(Some(KEY), Some("tok")), Auth::Sign(k) if k == KEY));
    assert!(matches!(auth_from_env(Some(KEY), None), Auth::Sign(_)));
    assert!(matches!(auth_from_env(None, Some("tok")), Auth::Token("tok")));
    assert!(matches!(auth_from_env(None, None), Auth::Token("")));
    let up = KEY.to_uppercase();
    for bad in ["", "abc", &KEY[1..], &up, "0123456789ab", &format!("{KEY}0"), &KEY.replace('f', "g")] {
        assert!(!valid_key(bad), "{bad}");
        let bad: &'static str = Box::leak(bad.to_string().into_boxed_str());
        assert!(std::panic::catch_unwind(|| auth_from_env(Some(bad), Some("tok"))).is_err(), "{bad}");
    }
}

#[test]
fn the_mode_mark_is_what_build_s3_reads() {
    assert_eq!(Auth::Sign(KEY).mark(), "SCRYAUTH:signed|");
    assert_eq!(Auth::Token("tok").mark(), "SCRYAUTH:clear-token|");
    assert_eq!(Auth::Token("").mark(), "SCRYAUTH:no-key|");
}
