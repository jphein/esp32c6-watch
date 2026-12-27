//! Deterministic magical device names — a faithful `no_std` port of
//! realm-sigil's `GenerateName` (github.com/jphein/realm-sigil), vendored
//! VERBATIM from smol's `rust/clock/src/net/names.rs` (#34). A device's
//! `(adjective, noun)` matches `sigil.generate_name(hex(seed), realm)` in
//! Go/Python/JS for any `u32` seed, so any device's name is reproducible
//! off-device.
//!
//! ⚠️ CORPUS-DRIFT WARNING — pinned deliberately. This table is copied
//! verbatim from sigil's GENERATED embeds (`go/realms.go` ==
//! `python/realm_sigil/realms.py` == `js/realms.js`; all three byte-identical,
//! 20 adjectives / 20 nouns per realm), via smol's names.rs — the exact
//! snapshot the rest of the fleet runs. If sigil ever re-runs its word-sync,
//! do NOT re-copy: every watch's name — and its per-watch OTA topic — would
//! change. Name stability is the point.
//!
//! On top of the verbatim core, this crate adds the MAC-seed path (issue #34,
//! smol research B2): [`seed_from_mac`], [`node_id_from_mac`] and the
//! lowercase topic-safe [`Sigil`] string ("arcane-aegis"). All heap-free,
//! zero-alloc, host-testable (`cargo test -p sigil-id`).

#![cfg_attr(not(test), no_std)]

// --- verbatim core: smol rust/clock/src/net/names.rs ------------------------

/// A realm's word corpus. `name = "{adjectives[seed % |A|]} {nouns[(seed>>8) % |N|]}"`.
pub struct Realm {
    pub adjectives: &'static [&'static str],
    pub nouns: &'static [&'static str],
}

/// The `fantasy` realm — verbatim from sigil's generated corpus (20 adj / 20 noun).
pub static FANTASY: Realm = Realm {
    adjectives: &[
        "Arcane", "Blazing", "Celestial", "Draconic", "Eldritch", "Fabled", "Gilded",
        "Hallowed", "Infernal", "Jade", "Kindled", "Luminous", "Mythic", "Noble", "Obsidian",
        "Primal", "Radiant", "Spectral", "Twilight", "Valiant",
    ],
    nouns: &[
        "Aegis", "Beacon", "Crown", "Dominion", "Ember", "Forge", "Grimoire", "Herald",
        "Insignia", "Jewel", "Keystone", "Lantern", "Monolith", "Nexus", "Oracle", "Pinnacle",
        "Quartz", "Relic", "Sigil", "Throne",
    ],
};

/// The `forge` realm — verbatim from realm-sigil `words/realms.json` (14 adj /
/// 14 noun), for naming **BUILDS**, never devices.
///
/// Two namespaces, deliberately kept apart (realm-sigil's own rule): [`FANTASY`]
/// names a *device* — an identity that outlives every flash — while `forge`
/// names a *build* — provenance. "arcane-aegis is running Bellowed Kiln"
/// only reads unambiguously because the two words can never be confused for
/// each other's kind. They overlap on exactly one word (`forge`, an adjective
/// in one and a noun in the other), which cannot produce a colliding full name.
///
/// Unlike [`FANTASY`] this table is NOT pinned-forever: build names are
/// ephemeral, so a future re-sync from sigil costs nothing but a different word
/// on the next build. Renaming a *device* would change its MQTT topic.
///
/// 14 x 14 = 196 pairs, so two builds ~196 apart may share a name — which is
/// why the short hash is displayed beside it and is the actual identifier. The
/// words exist so a human can tell two builds apart at a glance on a 410 px
/// panel, where seven hex characters all look alike.
pub static FORGE: Realm = Realm {
    adjectives: &[
        "Molten", "Hammered", "Tempered", "Forged", "Glowing", "Smoldering", "Sparking",
        "Kilned", "Ironclad", "Wrought", "Bellowed", "Anvilled", "White-Hot", "Smelted",
    ],
    nouns: &[
        "Forge", "Anvil", "Kiln", "Quench", "Hammer", "Smithy", "Smelter", "Ironheart",
        "Wright", "Crucible", "Bellows", "Mold", "Ingot", "Foundry",
    ],
};

/// Name a BUILD from its git short hash, e.g. `"d8f228e"` -> `("Bellowed", "Kiln")`.
///
/// The seed is the hash parsed as hex, matching realm-sigil's `parse_hex(hash)`
/// in all four languages, so the name is independently checkable. There is **no
/// `sigil` CLI** — verify against the corpus itself:
///
/// ```text
/// python3 -c "
/// import json; d=json.load(open('$HOME/Projects/realm-sigil/words/realms.json'))['forge']
/// s=int('d7cdcee',16)
/// print(d['adjectives'][s%14], d['nouns'][(s>>8)%14])"   # -> Molten Forge
/// ```
///
/// Two boundaries for whoever checks: strip a trailing `*` first (a dirty build's
/// hash is a CONTENT hash that no generator can re-derive from git), and never
/// paste a full 40-char SHA — this returns `None` above 8 hex chars while the Go,
/// Python and JS implementations will happily name it, giving a different answer.
/// 8 chars is also the widest safe value: an old JS consumer using `>>` instead
/// of BigInt coerces to int32 and breaks for seeds >= 2^31, which is about half
/// of all 8-char hashes. A 7-char git short hash is < 2^28 and safe everywhere.
///
/// Returns `None` for a non-hex or empty string rather than guessing, so a build
/// with no git info reports that fact instead of a confident wrong name.
///
/// Accepts up to 8 hex chars (a u32); longer input is refused rather than
/// truncated, because silently using a *different* seed than the caller's hash
/// would break exactly the cross-tool agreement this exists to provide.
pub fn build_name_for_hash(hash: &str) -> Option<(&'static str, &'static str)> {
    if hash.is_empty() || hash.len() > 8 {
        return None;
    }
    let mut seed: u32 = 0;
    for b in hash.as_bytes() {
        let digit = match b {
            b'0'..=b'9' => b - b'0',
            b'a'..=b'f' => b - b'a' + 10,
            b'A'..=b'F' => b - b'A' + 10,
            _ => return None,
        };
        seed = (seed << 4) | digit as u32;
    }
    Some(name_for_seed(seed, &FORGE))
}

/// The realm every unit agrees on (sigil's `realm` string). LOCKED to fantasy,
/// matching the smol fleet — repoint it (and paste another realm's table from
/// sigil's generated source) to re-theme every device's name at once.
pub const REALM: &Realm = &FANTASY;

/// Knuth multiplicative-hash constant (2^32 / φ, rounded to odd). Spreads an 8-bit
/// id across all 32 seed bits — see [`seed_from_id`].
const GOLDEN_U32: u32 = 2_654_435_761;

/// Faithful port of sigil's index math: `adj = A[seed % |A|]`,
/// `noun = N[(seed >> 8) % |N|]`. Uses the list LENGTH (not a hard-coded 20),
/// exactly like sigil's Go/Python source. `(seed >> 8)` still leaves 24 bits
/// for the noun. Matches sigil for any `u32` seed.
#[inline]
pub fn name_for_seed(seed: u32, realm: &'static Realm) -> (&'static str, &'static str) {
    let adj = realm.adjectives[(seed as usize) % realm.adjectives.len()];
    let noun = realm.nouns[((seed >> 8) as usize) % realm.nouns.len()];
    (adj, noun)
}

/// Spread an 8-bit id across 32 bits so BOTH the adjective (`% |A|`) and the noun
/// (`(>>8) % |N|`) vary between adjacent ids. WITHOUT this every id < 256 has
/// `(seed >> 8) == 0` and shares noun index 0 — all nodes would get the same noun.
/// Off-device parity: `(id * 2654435761) & 0xFFFFFFFF`, which on-device is
/// exactly `wrapping_mul`.
#[inline]
pub fn seed_from_id(id: u8) -> u32 {
    (id as u32).wrapping_mul(GOLDEN_U32)
}

/// A node's `(adjective, noun)` from its logical id. Both mesh ends call this with
/// the id carried in the frame to get an identical name. `.1` is the noun; `.0`
/// is the adjective.
#[inline]
pub fn name_for_id(id: u8) -> (&'static str, &'static str) {
    name_for_seed(seed_from_id(id), REALM)
}

// --- MAC-seed extensions (issue #34; smol research B2) -----------------------

/// Zero-config seed from the factory MAC's low 32 bits — smol research B2,
/// verbatim. The 3-byte OUI (fleet-constant) is constant and
/// carries no entropy, so it is skipped. On-device the MAC comes from
/// `esp_hal::efuse::base_mac_address()` (esp-hal 1.1, `unstable` feature).
#[inline]
pub fn seed_from_mac(mac: [u8; 6]) -> u32 {
    u32::from_be_bytes([mac[2], mac[3], mac[4], mac[5]]) // skip constant OUI
}

/// A device's `(adjective, noun)` straight from its efuse MAC.
#[inline]
pub fn name_for_mac(mac: [u8; 6]) -> (&'static str, &'static str) {
    name_for_seed(seed_from_mac(mac), REALM)
}

/// Fold the efuse MAC to a mesh node id: XOR of the four [`seed_from_mac`]
/// bytes (documented convention — smol has no node-id-from-MAC precedent, so
/// this is the simplest fold that separates the fleet). The reserved and
/// sentinel ids are remapped by [`remap_node_id`]: 0 → 1, 255 → 254, and
/// **42 → 43** (#469).
///
/// 42 was originally left un-remapped on the reasoning that a derived 42 is a
/// "legitimately chosen id" and that the two-watch fleet check proves neither
/// lands on it — but that check only covers the two *current* MACs. Over the
/// full MAC space the fold mints 42 at ~1-in-256 under the fleet OUI, and 42 is
/// the config "unset" sentinel the #314 provisioning guardrails refuse BY NAME:
/// such a board is permanently un-OTA-able and invisible to `discover_fleet`.
/// So 42 must be remapped like the other reserveds — proven exhaustively by
/// `node_id_never_mints_reserved_or_sentinel` below.
///
/// Fleet (host-tested below): `…A7:2F:E4` → 122, `…A5:A7:F8` → 236 (neither is
/// 42, so the remap leaves both unchanged).
#[inline]
pub fn node_id_from_mac(mac: [u8; 6]) -> u8 {
    let s = seed_from_mac(mac);
    remap_node_id((s ^ (s >> 8) ^ (s >> 16) ^ (s >> 24)) as u8)
}

/// Nudge the fold output off the ids the fleet must never mint: 0 (reserved)
/// and 255 (broadcast-adjacent) to 1 / 254, and 42 (the #314 config-unset
/// sentinel) to 43. Pure `u8 → u8` so it is exhaustively testable over all 256
/// inputs (see `node_id_never_mints_reserved_or_sentinel`).
#[inline]
const fn remap_node_id(b: u8) -> u8 {
    match b {
        0 => 1,
        42 => 43,
        255 => 254,
        id => id,
    }
}

/// Longest possible sigil: longest adjective (9, "Celestial") + `-` +
/// longest noun (8, e.g. "Dominion") = 18; padded for slack. Exhaustively
/// verified by the `all_sigils_fit_and_are_topic_safe` host test.
pub const SIGIL_MAX: usize = 20;

/// A lowercase hyphenated sigil string ("arcane-aegis") in a fixed
/// buffer — zero-alloc, `Copy`, safe to embed in a `static`. Topic-safe by
/// construction (ASCII lowercase + `-`; no MQTT wildcards or separators).
#[derive(Clone, Copy)]
pub struct Sigil {
    buf: [u8; SIGIL_MAX],
    len: u8,
}

impl Sigil {
    pub fn as_str(&self) -> &str {
        core::str::from_utf8(&self.buf[..self.len as usize]).unwrap_or("")
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.buf[..self.len as usize]
    }
}

impl core::fmt::Display for Sigil {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Format a seed's name as a lowercase sigil ("arcane-aegis"). Bounded
/// writes (a corpus word that ever outgrew [`SIGIL_MAX`] would truncate, not
/// panic — and the host test would catch it first).
pub fn sigil_for_seed(seed: u32) -> Sigil {
    let (adj, noun) = name_for_seed(seed, REALM);
    let mut buf = [0u8; SIGIL_MAX];
    let mut len = 0usize;
    for &b in adj.as_bytes().iter().chain(b"-").chain(noun.as_bytes()) {
        if len == SIGIL_MAX {
            break;
        }
        buf[len] = b.to_ascii_lowercase();
        len += 1;
    }
    Sigil { buf, len: len as u8 }
}

/// A device's lowercase sigil straight from its efuse MAC.
#[inline]
pub fn sigil_for_mac(mac: [u8; 6]) -> Sigil {
    sigil_for_seed(seed_from_mac(mac))
}

// --- Known-fleet node-id → sigil (issue #35, watch-to-watch ping) ------------

/// The build-time fleet table, `"id=sigil,id=sigil"` (from the gitignored build config `[env]`, variable
/// `FLEET_NODES`; unset means an empty table). The id is a lossy XOR fold of the efuse MAC (or an allocated id),
/// so it cannot be inverted to a seed: id-only frames (PING/PINGACK) need this lookup to greet a peer by its
/// TRUE per-device sigil. No device is named in the source.
pub const FLEET_ENV: &str = match option_env!("FLEET_NODES") {
    Some(s) => s,
    None => "",
};

/// Look `id` up in a `"id=sigil,id=sigil"` table. Entries that do not parse (no `=`, an id outside 0..=255, an
/// empty sigil) are skipped; the first entry for an id wins.
pub fn lookup_node(table: &'static str, id: u8) -> Option<&'static str> {
    for entry in table.split(',') {
        let Some((n, sigil)) = entry.split_once('=') else { continue };
        let (n, sigil) = (n.trim(), sigil.trim());
        if sigil.is_empty() {
            continue;
        }
        if n.parse::<u8>() == Ok(id) {
            return Some(sigil);
        }
    }
    None
}

/// The known fleet's sigil for a mesh node id ([`FLEET_ENV`]); `None` for
/// ids outside the fleet (callers fall back to the frame's source MAC via
/// [`sigil_for_mac`], or to the id-seeded roster name).
pub fn sigil_for_node(id: u8) -> Option<&'static str> {
    lookup_node(FLEET_ENV, id)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Synthetic efuse base MACs in the RFC 7042 documentation range (`esp_hal::efuse::base_mac_address()` shape).
    const WATCH_A: [u8; 6] = [0x00, 0x00, 0x5E, 0x00, 0x53, 0x01];
    const WATCH_B: [u8; 6] = [0x00, 0x00, 0x5E, 0x00, 0x53, 0x02];

    /// Cross-language parity for the BUILD namespace: these pairs come from
    /// realm-sigil's own generator over `words/realms.json` forge, so a drift in
    /// this vendored table fails here instead of silently renaming builds.
    #[test]
    fn forge_build_names_match_sigil() {
        assert_eq!(build_name_for_hash("d8f228e"), Some(("Bellowed", "Kiln")));
        assert_eq!(build_name_for_hash("0000000"), Some(("Molten", "Forge")));
        // Case-insensitive: git prints lowercase, humans paste either.
        assert_eq!(build_name_for_hash("D8F228E"), build_name_for_hash("d8f228e"));
    }

    /// A missing or malformed hash must be REPORTED, not guessed. A build with
    /// no git info that confidently displays "Molten Forge" is worse than one
    /// that says it does not know — the whole point is trusting the label.
    #[test]
    fn forge_refuses_what_it_cannot_name() {
        assert_eq!(build_name_for_hash(""), None);
        assert_eq!(build_name_for_hash("nothex!"), None);
        // 9 chars would overflow the u32 seed; refuse rather than truncate to a
        // seed the caller never asked for.
        assert_eq!(build_name_for_hash("d8f228e00"), None);
        assert_eq!(build_name_for_hash("d8f228e0"), Some(name_for_seed(0xd8f228e0, &FORGE)));
    }

    /// The device and build namespaces must not produce the same full name, or
    /// "X is running Y" stops being readable. Overlap on single words is fine
    /// (and expected: `forge`); a colliding PAIR is not.
    #[test]
    fn build_names_never_collide_with_device_names() {
        // A nested scan, not a HashSet: this crate is `no_std` (deliberately —
        // it links into firmware), so the test prelude has no `std` collections
        // and no `Iterator`. 196 x 256 comparisons is nothing at test time.
        let mut id = 0u16;
        while id <= u8::MAX as u16 {
            let (da, dn) = name_for_id(id as u8);
            let mut ai = 0;
            while ai < FORGE.adjectives.len() {
                let mut ni = 0;
                while ni < FORGE.nouns.len() {
                    assert!(
                        !(FORGE.adjectives[ai] == da && FORGE.nouns[ni] == dn),
                        "build name is also a device name"
                    );
                    ni += 1;
                }
                ai += 1;
            }
            id += 1;
        }
    }

    #[test]
    fn smol_parity_known_seeds() {
        assert_eq!(name_for_seed(0, REALM), ("Arcane", "Aegis"));
        assert_eq!(name_for_seed(1, REALM), ("Blazing", "Aegis"));
        assert_eq!(name_for_seed(0x100, REALM), ("Radiant", "Beacon")); // 256%20=16, 1%20=1
        // seed_from_id(42) = 42 * 2654435761 mod 2^32 = 4112119562
        assert_eq!(seed_from_id(42), 4_112_119_562);
        assert_eq!(name_for_id(42), ("Celestial", "Herald"));
    }

    /// Two synthetic watches: seeds, ids and sigils follow the documented derivation, and they stay separate.
    #[test]
    fn synthetic_macs() {
        // seed = the low four bytes big-endian; id = their XOR fold
        assert_eq!(seed_from_mac(WATCH_A), 0x5E00_5301);
        assert_eq!(seed_from_mac(WATCH_B), 0x5E00_5302);
        assert_eq!(node_id_from_mac(WATCH_A), 0x5E ^ 0x00 ^ 0x53 ^ 0x01);
        assert_eq!(node_id_from_mac(WATCH_B), 0x5E ^ 0x00 ^ 0x53 ^ 0x02);
        assert_eq!(sigil_for_mac(WATCH_A).as_str(), sigil_for_seed(0x5E00_5301).as_str());
        assert_eq!(sigil_for_mac(WATCH_B).as_str(), sigil_for_seed(0x5E00_5302).as_str());
        // De-collision guarantees: distinct, and neither lands back on the
        // config "unset" sentinel (42) or the remapped reserveds (0/255).
        assert_ne!(node_id_from_mac(WATCH_A), node_id_from_mac(WATCH_B));
        assert_ne!(sigil_for_mac(WATCH_A).as_str(), sigil_for_mac(WATCH_B).as_str());
        for mac in [WATCH_A, WATCH_B] {
            assert!(![0, 42, 255].contains(&node_id_from_mac(mac)));
        }
    }

    /// The build-time table: parse rules and the lookup contract.
    #[test]
    fn fleet_table_lookup() {
        let t = "122=alpha-one, 236=beta-two,176=gamma-three";
        assert_eq!(lookup_node(t, 122), Some("alpha-one"));
        assert_eq!(lookup_node(t, 236), Some("beta-two"), "white space around an entry is ignored");
        assert_eq!(lookup_node(t, 176), Some("gamma-three"));
        assert_eq!(lookup_node(t, 121), None, "an id outside the table is None");
        assert_eq!(lookup_node(t, 42), None);
        assert_eq!(lookup_node("", 1), None, "an empty table has nobody");
        assert_eq!(lookup_node("7=one,7=two", 7), Some("one"), "the first entry for an id wins");
        // entries that do not parse are skipped, the good ones around them still count
        let bad = "junk,300=toobig,-1=neg,x=y,9=,=nope,10=ok, ,11=fine";
        assert_eq!(lookup_node(bad, 10), Some("ok"));
        assert_eq!(lookup_node(bad, 11), Some("fine"));
        assert_eq!(lookup_node(bad, 9), None, "an empty sigil is no sigil");
        assert_eq!(lookup_node(bad, 255), None);
        assert_eq!(lookup_node("255=edge,0=zero", 255), Some("edge"));
        assert_eq!(lookup_node("255=edge,0=zero", 0), Some("zero"));
        assert_eq!(lookup_node("1=a=b", 1), Some("a=b"), "the first = splits; the rest is the sigil");
    }

    /// With no build variable the compiled-in table is empty: every id is off-fleet.
    #[test]
    fn unset_build_table_is_empty() {
        if FLEET_ENV.is_empty() {
            for id in 0u8..=255 {
                assert_eq!(sigil_for_node(id), None);
            }
        }
    }

    /// #469: the remap must NEVER emit a reserved (0/255) or the config-unset
    /// sentinel (42) — a board that minted 42 is refused by the #314 guardrails
    /// and is permanently un-OTA-able + invisible to discover_fleet. Exhaustive
    /// over the full fold-byte range (the two-MAC fleet check above proved this
    /// only for the current fleet, which is exactly how the 1-in-256 42 slipped
    /// through). remap_node_id is pure u8→u8, so 256 cases is a complete proof.
    #[test]
    fn node_id_never_mints_reserved_or_sentinel() {
        for b in 0u8..=255 {
            let r = remap_node_id(b);
            assert!(
                ![0u8, 42, 255].contains(&r),
                "fold byte {b} remapped to reserved/sentinel {r}"
            );
        }
        // The remap only moves the three reserved inputs; everything else is
        // identity (so the fleet's 122/236 are untouched).
        assert_eq!(remap_node_id(0), 1);
        assert_eq!(remap_node_id(42), 43);
        assert_eq!(remap_node_id(255), 254);
        assert_eq!(remap_node_id(122), 122);
        assert_eq!(remap_node_id(236), 236);
    }

    /// Every (adjective, noun) combination fits SIGIL_MAX and is MQTT-topic-
    /// and-BLE-name safe (ASCII lowercase + '-', no wildcards/separators).
    #[test]
    fn all_sigils_fit_and_are_topic_safe() {
        for a in 0..REALM.adjectives.len() as u32 {
            for n in 0..REALM.nouns.len() as u32 {
                let seed = a | (n << 8); // adj = seed%20, noun = (seed>>8)%20
                let s = sigil_for_seed(seed);
                let (adj, noun) = name_for_seed(seed, REALM);
                assert_eq!(s.as_str().len(), adj.len() + 1 + noun.len());
                assert!(s
                    .as_str()
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b == b'-'));
            }
        }
    }

    /// The 0/255 remap in the node-id fold.
    #[test]
    fn node_id_reserved_remap() {
        // mac[2..6] chosen so the XOR fold hits 0 and 255 exactly.
        let zero_fold = [0x98, 0xA3, 0xAA, 0xAA, 0xAA, 0xAA]; // AA^AA^AA^AA = 0
        assert_eq!(node_id_from_mac(zero_fold), 1);
        let ff_fold = [0x98, 0xA3, 0xFF, 0x00, 0x00, 0x00]; // FF^00^00^00 = FF
        assert_eq!(node_id_from_mac(ff_fold), 254);
    }
}
