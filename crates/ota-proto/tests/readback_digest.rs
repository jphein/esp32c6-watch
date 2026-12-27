//! The readback digest, in the call shape the leaf uses (src/net/ota_mesh.rs, `MeshImageSink::finalize`):
//! re-read the written image 4096 bytes at a time into one buffer, `Sha256::new()` / `update` /
//! `finalize()`, then compare `digest[..]` with the manifest's `sha256[..]`. The firmware function cannot
//! run on a host (flash, esp-hal), so these rows run the same sha2 calls over the public FIPS 180-4
//! vectors; they pin that the sha2 the workspace builds against (0.11 here) gives the right digest for
//! one block, two blocks and a million-byte stream in 4 KB reads, and that a one-byte change anywhere
//! (image or expected digest) is a mismatch. Public test data only.
use ota_proto::sha256;
use sha2::{Digest, Sha256};

const ABC: [u8; 32] = [
    0xba, 0x78, 0x16, 0xbf, 0x8f, 0x01, 0xcf, 0xea, 0x41, 0x41, 0x40, 0xde, 0x5d, 0xae, 0x22, 0x23,
    0xb0, 0x03, 0x61, 0xa3, 0x96, 0x17, 0x7a, 0x9c, 0xb4, 0x10, 0xff, 0x61, 0xf2, 0x00, 0x15, 0xad,
];
// FIPS 180-4 appendix B.2: the 448-bit (56-byte), two-block message.
const TWO_BLOCK_MSG: &[u8] = b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq";
const TWO_BLOCK: [u8; 32] = [
    0x24, 0x8d, 0x6a, 0x61, 0xd2, 0x06, 0x38, 0xb8, 0xe5, 0xc0, 0x26, 0x93, 0x0c, 0x3e, 0x60, 0x39,
    0xa3, 0x3c, 0xe4, 0x59, 0x64, 0xff, 0x21, 0x67, 0xf6, 0xec, 0xed, 0xd4, 0x19, 0xdb, 0x06, 0xc1,
];
// FIPS 180-4 appendix B.3: one million 'a'.
const MILLION_A: [u8; 32] = [
    0xcd, 0xc7, 0x6e, 0x5c, 0x99, 0x14, 0xfb, 0x92, 0x81, 0xa1, 0xc7, 0xe2, 0x84, 0xd7, 0x3e, 0x67,
    0xf1, 0x80, 0x9a, 0x48, 0xa4, 0x97, 0x20, 0x0e, 0x04, 0x6d, 0x39, 0xcc, 0xc7, 0x11, 0x2c, 0xd0,
];

/// `MeshImageSink::finalize`'s loop: the digest and the number of reads it took, or `None` when the loop
/// stopped making progress. The firmware loop would spin forever on a read that returns 0 bytes; a test
/// that hangs is no test (a mutant that reads one byte too few ran for over an hour before being killed),
/// so the mirror counts reads and gives up on the first read past the most a correct loop needs, `ceil(size / 4096)`.
fn readback(flash: &[u8], size: u32) -> Option<([u8; 32], u32)> {
    readback_with(flash, size, |remaining| remaining.min(4096))
}

/// The loop with its per-read length as a parameter, so a test can drive the "no progress" case itself.
fn readback_with(flash: &[u8], size: u32, step: impl Fn(usize) -> usize) -> Option<([u8; 32], u32)> {
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 4096];
    let mut done = 0u32;
    let mut reads = 0u32;
    let most = size.div_ceil(4096);
    while done < size {
        if reads >= most {
            return None;
        }
        let n = step((size - done) as usize).min(buf.len());
        buf[..n].copy_from_slice(&flash[done as usize..done as usize + n]);
        hasher.update(&buf[..n]);
        done += n as u32;
        reads += 1;
    }
    let digest: [u8; 32] = hasher.finalize().into();
    Some((digest, reads))
}

/// The loop and the comparison: `Some(true)` when the digest MATCHES, `Some(false)` on a mismatch (the
/// firmware returns false on `!=`), `None` when the loop gave up, which is not a mismatch.
fn matches_with(flash: &[u8], size: u32, sha256: &[u8; 32], step: impl Fn(usize) -> usize) -> Option<bool> {
    readback_with(flash, size, step).map(|(digest, _)| digest[..] == sha256[..])
}

fn readback_matches(flash: &[u8], size: u32, sha256: &[u8; 32]) -> Option<bool> {
    matches_with(flash, size, sha256, |remaining| remaining.min(4096))
}

#[test]
fn readback_digest_matches_the_fips_abc_vector() {
    assert_eq!(readback_matches(b"abc", 3, &ABC), Some(true));
}

#[test]
fn readback_digest_matches_the_fips_two_block_vector() {
    assert_eq!(readback_matches(TWO_BLOCK_MSG, TWO_BLOCK_MSG.len() as u32, &TWO_BLOCK), Some(true));
}

#[test]
fn readback_digest_matches_the_fips_million_a_vector_in_4k_reads() {
    let flash = vec![b'a'; 1_000_000];
    // 244 full 4096-byte reads and one of 576: the loop's last, short read is the case worth having.
    assert_eq!(1_000_000 % 4096, 576);
    assert_eq!(readback_matches(&flash, 1_000_000, &MILLION_A), Some(true));
}

#[test]
fn readback_hashes_only_size_bytes_even_when_the_slot_holds_more() {
    // the slot is bigger than the image: bytes past `size` (old data) must not enter the digest
    let mut flash = b"abc".to_vec();
    flash.extend_from_slice(&[0xee; 5000]);
    assert_eq!(readback_matches(&flash, 3, &ABC), Some(true));
}

#[test]
fn one_wrong_byte_in_the_image_or_the_expected_digest_is_a_mismatch() {
    assert_eq!(readback_matches(b"abd", 3, &ABC), Some(false), "image changed");
    let mut wrong = ABC;
    wrong[31] ^= 1;
    assert_eq!(readback_matches(b"abc", 3, &wrong), Some(false), "expected digest changed");
    let mut late = vec![b'a'; 1_000_000];
    late[999_999] = b'b';
    assert_eq!(readback_matches(&late, 1_000_000, &MILLION_A), Some(false), "last byte of a long image changed");
}

#[test]
fn the_library_wrapper_agrees_with_the_readback_loop() {
    assert_eq!(sha256(b"abc"), ABC);
    assert_eq!(sha256(TWO_BLOCK_MSG), TWO_BLOCK);
    assert_eq!(sha256(&vec![b'a'; 1_000_000]), MILLION_A);
}

#[test]
fn the_loop_takes_exactly_one_read_per_4k_and_a_short_last_one() {
    let flash = vec![b'a'; 1_000_000];
    let (digest, reads) = readback(&flash, 1_000_000).expect("a correct loop finishes");
    assert_eq!(digest, MILLION_A);
    assert_eq!(reads, 245, "244 full reads and one of 576");
    assert_eq!(readback(b"abc", 3).map(|(_, r)| r), Some(1));
    assert_eq!(readback(&[], 0).map(|(_, r)| r), Some(0), "an empty image reads nothing");
    assert_eq!(readback(&vec![0u8; 4096], 4096).map(|(_, r)| r), Some(1), "exactly one block is one read");
}


#[test]
fn a_loop_whose_read_returns_nothing_is_reported_and_does_not_spin() {
    // the bound's own control, through the real loop: a step of 0 never advances
    assert_eq!(readback_with(b"abc", 3, |_| 0), None);
    assert_eq!(readback_with(&vec![b'a'; 10_000], 10_000, |_| 0), None);
    // one byte short on the last read only (the shape of the old hang) is also caught
    let flash = vec![b'a'; 4097];
    assert_eq!(readback_with(&flash, 4097, |r| if r <= 4096 { r - 1 } else { 4096 }), None);
    // and a correct step through the same function is not
    assert!(readback_with(&flash, 4097, |r| r.min(4096)).is_some());
}

#[test]
fn a_loop_that_needs_one_read_more_than_a_correct_one_is_refused() {
    // no slack: a correct loop takes exactly ceil(size / 4096) reads, so one more is a loop that is not
    // making the progress the firmware's does
    assert_eq!(readback_with(&vec![b'a'; 4096], 4096, |r| r.min(4095)), None, "2 reads for 1 block");
    assert_eq!(readback_with(&vec![b'a'; 8192], 8192, |r| r.min(4095)), None, "3 reads for 2 blocks");
    assert!(readback_with(&vec![b'a'; 8192], 8192, |r| r.min(4096)).is_some());
}

#[test]
fn a_loop_that_gave_up_is_told_apart_from_a_mismatch() {
    assert_eq!(matches_with(b"abc", 3, &ABC, |_| 0), None, "gave up");
    assert_eq!(matches_with(b"abd", 3, &ABC, |r| r.min(4096)), Some(false), "a mismatch");
    assert_eq!(matches_with(b"abc", 3, &ABC, |r| r.min(4096)), Some(true), "a match");
}
