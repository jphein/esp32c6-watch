//! One row per branch of the descriptor logic, so that deleting a branch fails its row.
//! The mutants that prove it are recorded in the PR body (not here).
use target_desc::*;

const C6: u8 = CHIP_ESP32C6;

fn id(chip: u8, compat: u8, ver: u8) -> TargetId {
    TargetId { desc_version: ver, chip, features: 3, compat, min_from_compat: compat }
}
fn good() -> [u8; DESC_LEN] { id(C6, GUI_COMPAT, DESC_VERSION).encode() }
fn other() -> [u8; DESC_LEN] { id(CHIP_ESP32S3, GUI_COMPAT, DESC_VERSION).encode() }
fn scan_all(parts: &[&[u8]]) -> Result<TargetId, TargetReject> {
    let mut s = DescScan::new();
    for p in parts { s.feed(p); }
    s.verdict()
}

// ---- decode -----------------------------------------------------------------
#[test] fn decode_round_trip() {
    let t = TargetId { desc_version: 1, chip: C6, features: 0x0302, compat: 200, min_from_compat: 150 };
    assert_eq!(decode(&t.encode()), Some(t));
}
#[test] fn decode_short_input_is_none() {
    assert_eq!(decode(&good()[..DESC_LEN - 1]), None);
    assert_eq!(decode(&[]), None);
}
#[test] fn decode_wrong_magic_is_none() {
    let mut r = good(); r[0] = b'X';
    assert_eq!(decode(&r), None);
}
#[test] fn decode_wrong_magic_with_a_valid_checksum_is_none() {
    // the checksum covers the magic, so a record with another magic and a recomputed checksum
    // passes the checksum test: only the magic test refuses it
    let mut r = good(); r[0] = b'X';
    let mut h: u32 = 0x811c_9dc5;
    for b in &r[..12] { h ^= *b as u32; h = h.wrapping_mul(0x0100_0193); }
    r[12..].copy_from_slice(&h.to_le_bytes());
    assert_eq!(decode(&r), None);
}
#[test] fn decode_every_bit_flip_is_none() {
    // magic bits fail the magic test; every other bit fails the checksum
    for bit in 0..DESC_LEN * 8 {
        let mut r = good(); r[bit / 8] ^= 1 << (bit % 8);
        assert_eq!(decode(&r), None, "bit {bit}");
    }
}
#[test] fn decode_accepts_a_newer_descriptor_version() {
    let r = id(C6, GUI_COMPAT, 2).encode();
    assert_eq!(decode(&r).map(|t| t.desc_version), Some(2), "decodes, so the caller can name DescVersion");
}
#[test] fn decode_reads_trailing_bytes_beyond_the_record() {
    let mut v = [0u8; 40]; v[..16].copy_from_slice(&good());
    assert_eq!(decode(&v), Some(id(C6, GUI_COMPAT, DESC_VERSION)));
}
#[test] fn encode_layout_is_the_wire_format() {
    let r = TargetId { desc_version: 1, chip: 2, features: 0x0403, compat: 200, min_from_compat: 199 }.encode();
    assert_eq!(&r[..4], b"SMLT");
    assert_eq!(&r[4..12], &[1, 2, 3, 4, 200, 199, 0, 0]);
    // FNV-1a/32 of r[..12], little endian
    let mut h: u32 = 0x811c_9dc5;
    for b in &r[..12] { h ^= *b as u32; h = h.wrapping_mul(0x0100_0193); }
    assert_eq!(&r[12..], &h.to_le_bytes());
}

// ---- decide_gui: one row per verdict ---------------------------------------------
#[test] fn gate_valid_record_is_ok() { assert_eq!(decide_gui(id(C6, GUI_COMPAT, 1), C6), Ok(())); }
#[test] fn gate_top_of_the_gui_namespace_is_ok() { assert_eq!(decide_gui(id(C6, 255, 1), C6), Ok(())); }
#[test] fn gate_descriptor_version_2_is_descversion() {
    assert_eq!(decide_gui(id(C6, GUI_COMPAT, 2), C6), Err(TargetReject::DescVersion));
}
#[test] fn gate_version_0_is_accepted() { assert_eq!(decide_gui(id(C6, GUI_COMPAT, 0), C6), Ok(())); }
#[test] fn gate_wrong_chip_is_chip() {
    assert_eq!(decide_gui(id(CHIP_ESP32S3, GUI_COMPAT, 1), C6), Err(TargetReject::Chip));
    assert_eq!(decide_gui(id(CHIP_UNKNOWN, GUI_COMPAT, 1), C6), Err(TargetReject::Chip));
}
#[test] fn gate_compat_1_is_fleetflavor() {
    assert_eq!(decide_gui(id(C6, 1, 1), C6), Err(TargetReject::FleetFlavor));
}
#[test] fn gate_compat_just_below_the_floor_is_fleetflavor() {
    assert_eq!(decide_gui(id(C6, GUI_COMPAT - 1, 1), C6), Err(TargetReject::FleetFlavor));
}
#[test] fn gate_order_version_then_chip_then_flavor() {
    assert_eq!(decide_gui(id(CHIP_ESP32S3, 1, 2), C6), Err(TargetReject::DescVersion));
    assert_eq!(decide_gui(id(CHIP_ESP32S3, 1, 1), C6), Err(TargetReject::Chip));
}
#[test] fn gate_ignores_min_from_compat() {
    let mut t = id(C6, 201, 1); t.min_from_compat = 250;
    assert_eq!(decide_gui(t, C6), Ok(()));
}
#[test] fn labels_are_the_stable_strings() {
    assert_eq!(TargetReject::Absent.label(), "tgt-absent");
    assert_eq!(TargetReject::Ambiguous.label(), "tgt-ambiguous");
    assert_eq!(TargetReject::DescVersion.label(), "tgt-descver");
    assert_eq!(TargetReject::Chip.label(), "tgt-chip");
    assert_eq!(TargetReject::FleetFlavor.label(), "tgt-flavor");
}

// ---- DescScan verdicts ---------------------------------------------------------
#[test] fn scan_absent() {
    assert_eq!(scan_all(&[]), Err(TargetReject::Absent));
    assert_eq!(scan_all(&[&[7u8; 300]]), Err(TargetReject::Absent));
}
#[test] fn scan_garbled_checksum_is_absent() {
    let mut r = good(); r[13] ^= 0x40;
    let mut img = [7u8; 64]; img[20..36].copy_from_slice(&r);
    assert_eq!(scan_all(&[&img]), Err(TargetReject::Absent));
}
#[test] fn scan_magic_alone_without_a_record_is_absent() {
    let mut img = [0u8; 64]; img[10..14].copy_from_slice(b"SMLT");
    assert_eq!(scan_all(&[&img]), Err(TargetReject::Absent));
}
#[test] fn scan_record_truncated_at_end_of_image_is_absent() {
    let r = good();
    let mut img = [7u8; 115]; img[100..].copy_from_slice(&r[..15]);
    assert_eq!(scan_all(&[&img]), Err(TargetReject::Absent));
}
#[test] fn scan_record_ending_exactly_at_end_of_image_is_found() {
    let mut img = [7u8; 100]; img[84..].copy_from_slice(&good());
    assert_eq!(scan_all(&[&img]), Ok(id(C6, GUI_COMPAT, 1)));
}
#[test] fn scan_record_at_the_very_start_is_found() {
    let mut img = [7u8; 100]; img[..16].copy_from_slice(&good());
    assert_eq!(scan_all(&[&img]), Ok(id(C6, GUI_COMPAT, 1)));
}
#[test] fn scan_two_different_records_is_ambiguous() {
    let (a, b) = (good(), other());
    assert_eq!(scan_all(&[&[7u8; 50], &a, &[7u8; 50], &b]), Err(TargetReject::Ambiguous));
    assert_eq!(scan_all(&[&b, &[7u8; 50], &a]), Err(TargetReject::Ambiguous), "order does not matter");
}
#[test] fn scan_ambiguity_is_sticky() {
    let (a, b) = (good(), other());
    assert_eq!(scan_all(&[&a, &b, &a, &[7u8; 99]]), Err(TargetReject::Ambiguous));
}
#[test] fn scan_the_same_record_twice_is_ok() {
    let a = good();
    assert_eq!(scan_all(&[&a, &[7u8; 50], &a]), Ok(id(C6, GUI_COMPAT, 1)));
}
#[test] fn scan_valid_record_is_ok() {
    assert_eq!(scan_all(&[&[7u8; 50], &good(), &[7u8; 50]]), Ok(id(C6, GUI_COMPAT, 1)));
}
#[test] fn scan_returns_the_record_even_when_the_gate_would_refuse_it() {
    let r = id(CHIP_ESP32S3, 1, 2).encode();
    assert_eq!(scan_all(&[&r]), Ok(id(CHIP_ESP32S3, 1, 2)), "the scan finds; decide_gui judges");
}

// ---- a record straddling feed boundaries -------------------------------------------
const CHUNKS: [usize; 9] = [1, 15, 16, 17, 4095, 4096, 4097, 8192, 9000];

/// An image of `len` bytes with `rec` at `at`, fed in `chunk`-sized pieces.
fn fed(len: usize, at: usize, rec: &[u8; 16], chunk: usize) -> Result<TargetId, TargetReject> {
    let mut img = vec![7u8; len];
    img[at..at + 16].copy_from_slice(rec);
    let mut s = DescScan::new();
    for c in img.chunks(chunk) { s.feed(c); }
    s.verdict()
}
#[test] fn straddle_every_offset_around_each_boundary_at_every_chunk_size() {
    let r = good();
    for &chunk in &CHUNKS {
        // an image of two-and-a-bit chunks (>= 3 feeds), the record placed so it crosses the
        // first, and the second, boundary at every offset
        let len = (chunk * 2 + 40).max(64);
        for boundary in [chunk, chunk * 2] {
            for back in 0..=16usize {
                let Some(at) = boundary.checked_sub(back) else { continue };
                if at + 16 > len { continue; }
                assert_eq!(fed(len, at, &r, chunk), Ok(id(C6, GUI_COMPAT, 1)), "chunk {chunk} boundary {boundary} at {at}");
            }
        }
    }
}
#[test] fn straddle_a_record_in_one_oversize_feed() {
    // a single feed larger than the 4096 window is split inside feed(); the split point is a boundary too
    let r = good();
    for len in [4097usize, 8192, 8193, 9000, 20_000] {
        let mid = len / 2;
        for at in [mid - 15, mid - 8, mid - 1, mid, 0, len - 16] {
            let mut img = vec![7u8; len]; img[at..at + 16].copy_from_slice(&r);
            let mut s = DescScan::new(); s.feed(&img);
            assert_eq!(s.verdict(), Ok(id(C6, GUI_COMPAT, 1)), "one feed of {len}, record at {at}");
        }
    }
}
#[test] fn straddle_every_split_of_one_record_across_two_feeds() {
    let r = good();
    for cut in 1..DESC_LEN {
        let mut s = DescScan::new();
        s.feed(&[0u8; 37]); s.feed(&r[..cut]); s.feed(&r[cut..]); s.feed(&[1u8; 5]);
        assert_eq!(s.verdict(), Ok(id(C6, GUI_COMPAT, 1)), "cut {cut}");
    }
}
#[test] fn straddle_a_record_split_over_three_one_byte_feeds_and_more() {
    let r = good();
    let mut s = DescScan::new();
    for b in [0u8; 20] { s.feed(&[b]); }
    for b in r { s.feed(&[b]); }
    assert_eq!(s.verdict(), Ok(id(C6, GUI_COMPAT, 1)));
}
#[test] fn straddle_records_with_a_different_one_across_boundaries_are_ambiguous() {
    let (a, b) = (good(), other());
    for &chunk in &CHUNKS {
        let len = chunk * 3 + 64;
        let mut img = vec![7u8; len];
        let at1 = chunk.saturating_sub(8); img[at1..at1 + 16].copy_from_slice(&a);
        let at2 = (chunk * 2 + 5).max(at1 + 16); // chunk 1 must not land on the first record
        img[at2..at2 + 16].copy_from_slice(&b);
        let mut s = DescScan::new(); for c in img.chunks(chunk) { s.feed(c); }
        assert_eq!(s.verdict(), Err(TargetReject::Ambiguous), "chunk {chunk}");
    }
}
#[test] fn straddle_the_same_record_across_boundaries_twice_is_ok() {
    let a = good();
    for &chunk in &CHUNKS {
        let len = chunk * 3 + 64;
        let mut img = vec![7u8; len];
        let at1 = chunk.saturating_sub(8); img[at1..at1 + 16].copy_from_slice(&a);
        let at2 = (chunk * 2 + 5).max(at1 + 16); // chunk 1 must not land on the first record
        img[at2..at2 + 16].copy_from_slice(&a);
        let mut s = DescScan::new(); for c in img.chunks(chunk) { s.feed(c); }
        assert_eq!(s.verdict(), Ok(id(C6, GUI_COMPAT, 1)), "chunk {chunk}");
    }
}
#[test] fn the_tail_is_not_stale_after_a_long_feed() {
    // a half record, then a LONG feed of junk, then the other half: must NOT join
    let r = good();
    let mut s = DescScan::new();
    s.feed(&r[..8]); s.feed(&[7u8; 5000]); s.feed(&r[8..]);
    assert_eq!(s.verdict(), Err(TargetReject::Absent));
}
#[test] fn an_empty_feed_changes_nothing() {
    let r = good();
    let mut s = DescScan::new();
    s.feed(&r[..9]); s.feed(&[]); s.feed(&r[9..]);
    assert_eq!(s.verdict(), Ok(id(C6, GUI_COMPAT, 1)));
}

// ---- the scanner against a brute-force oracle, over random images and random feed sizes ------------
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 { self.0 ^= self.0 << 13; self.0 ^= self.0 >> 7; self.0 ^= self.0 << 17; self.0 }
    fn below(&mut self, m: usize) -> usize { (self.next() % m as u64) as usize }
}
fn oracle(buf: &[u8]) -> Result<TargetId, TargetReject> {
    let (mut found, mut amb) = (None, false);
    if buf.len() >= DESC_LEN {
        for i in 0..=buf.len() - DESC_LEN {
            if let Some(t) = decode(&buf[i..i + DESC_LEN]) {
                match found { None => found = Some(t), Some(p) if p != t => amb = true, _ => {} }
            }
        }
    }
    if amb { Err(TargetReject::Ambiguous) } else { found.ok_or(TargetReject::Absent) }
}
#[test] fn scanner_matches_the_oracle_on_random_images_and_feed_sizes() {
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    for case in 0..3000 {
        let len = rng.below(20_000);
        let mut buf: Vec<u8> = (0..len).map(|_| rng.next() as u8).collect();
        for _ in 0..rng.below(4) {
            if buf.len() < DESC_LEN { break; }
            let r = match rng.below(5) {
                0 => good(), 1 => other(), 2 => id(C6, 1, 1).encode(), 3 => id(C6, 201, 1).encode(),
                _ => { let mut x = good(); x[rng.below(16)] ^= 1 << rng.below(8); x }
            };
            let at = if rng.below(6) == 0 { buf.len() - DESC_LEN } else { rng.below(buf.len() - DESC_LEN + 1) };
            buf[at..at + DESC_LEN].copy_from_slice(&r);
        }
        let mut s = DescScan::new();
        let mut i = 0;
        while i < buf.len() {
            let n = 1 + match rng.below(4) { 0 => rng.below(20), 1 => rng.below(300), 2 => rng.below(5000), _ => 4096 + rng.below(3) };
            let e = (i + n).min(buf.len());
            s.feed(&buf[i..e]);
            i = e;
        }
        assert_eq!(s.verdict(), oracle(&buf), "case {case} len {len}");
    }
}
