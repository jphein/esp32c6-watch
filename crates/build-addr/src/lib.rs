//! Compile-time IPv4 parsing for addresses that come from the build environment.
//!
//! The real LAN addresses live in the gitignored `.cargo/config.toml` `[env]` table, never in the tree. The
//! firmware reads them with `option_env!` and parses them here, in a `const`, so a malformed value stops the
//! build (a const-evaluation panic) instead of shipping a watch that dials a nonsense address.
#![no_std]

/// Parse a dotted quad. `None` for anything that is not exactly four decimal octets of one to three digits,
/// each at most 255, separated by single dots (no sign, no space, no empty part, no port).
pub const fn try_ipv4(s: &str) -> Option<[u8; 4]> {
    let b = s.as_bytes();
    let mut out = [0u8; 4];
    let mut part = 0usize;
    let mut val: u32 = 0;
    let mut digits = 0;
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c >= b'0' && c <= b'9' {
            val = val * 10 + (c - b'0') as u32;
            digits += 1;
            if val > 255 || digits > 3 {
                return None;
            }
        } else if c == b'.' {
            if digits == 0 || part >= 3 {
                return None;
            }
            out[part] = val as u8;
            part += 1;
            val = 0;
            digits = 0;
        } else {
            return None;
        }
        i += 1;
    }
    if digits == 0 || part != 3 {
        return None;
    }
    out[3] = val as u8;
    Some(out)
}

/// [`try_ipv4`] for a `const` context: a malformed value is a compile error.
pub const fn ipv4(s: &str) -> [u8; 4] {
    match try_ipv4(s) {
        Some(o) => o,
        None => panic!("bad IPv4 address in the build environment (need four dotted octets, each 0..=255)"),
    }
}

/// The build variables whose unset state means a documentation address is compiled in (stub: the next commit
/// fills it in).
pub const LAN_VARS: &[&str] = &[];

/// Write one `cargo:warning=` line per unset (or empty) variable of [`LAN_VARS`]; returns how many (stub).
pub fn unset_warnings<'a>(_get: impl Fn(&str) -> Option<&'a str>, _out: &mut impl core::fmt::Write) -> Result<usize, core::fmt::Error> {
    Ok(0)
}
