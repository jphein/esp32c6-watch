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

/// The build variables whose unset state means a documentation address is compiled in. `tools/lan-env-check.sh`
/// reads this list, `build.rs` warns for each unset one, and every one is read with `option_env!` in `src/net`.
pub const LAN_VARS: &[&str] = &[
    "OTA_URL",
    "SCRY_HOST",
    "MQTT_BROKER",
    "STT_BRIDGE_IP",
    "STORY_DAEMON_HOST",
    "STORY_DAEMON_IP",
];

/// True for a value that is a documentation placeholder, not a setting (stub: the next commit fills it in).
pub fn is_example(_v: &str) -> bool {
    false
}

/// Write one `cargo:warning=` line per unset (or empty) variable of [`LAN_VARS`] and return how many. `get`
/// answers "what is this variable's value"; a value is never written, only the variable's name.
pub fn unset_warnings<'a>(
    get: impl Fn(&str) -> Option<&'a str>,
    out: &mut impl core::fmt::Write,
) -> Result<usize, core::fmt::Error> {
    let mut n = 0;
    for v in LAN_VARS {
        if get(v).is_none_or(|s| s.is_empty()) {
            writeln!(out, "cargo:warning={v} unset, using documentation address")?;
            n += 1;
        }
    }
    Ok(n)
}

/// A build value that must not be empty: an empty `STORY_DAEMON_HOST` would resolve to nothing. In a `const`, an
/// empty value is a compile error.
pub const fn nonempty(s: &str) -> &str {
    if s.is_empty() {
        panic!("empty value in the build environment (set it, or leave the variable unset)");
    }
    s
}
