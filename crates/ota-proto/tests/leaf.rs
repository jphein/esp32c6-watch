//! The leaf session state machine, driven end-to-end with a Vec sink — the
//! window advance, re-ack, NAK cadence, finalize choreography, and deadlines.
//! (The Accept path of evaluate_meta needs a real signature over the baked
//! pubkey and is exercised on the bench; the rejection paths are covered here
//! and the gate itself has its own tests.)

use ota_proto::leaf::{
    ImageSink, LeafAction, LeafSession, MetaVerdict, RefusalGround, total_chunks, LEAF_IDLE_NAK_MS,
    LEAF_FIRST_CHUNK_GRACE_MS, LEAF_PROGRESS_STALL_MS, LEAF_SESSION_MAX_MS,
};
use ota_proto::{parse_ota_frame, OtaFrame, CHUNK_PAYLOAD, WINDOW_BYTES, WINDOW_CHUNKS};
use sha2::{Digest, Sha256};

struct VecSink {
    bytes: Vec<u8>,
    finalized: Option<(u32, [u8; 32])>,
    fail_feed: bool,
}
impl VecSink {
    fn new() -> Self {
        Self { bytes: Vec::new(), finalized: None, fail_feed: false }
    }
}
impl ImageSink for VecSink {
    fn feed_window(&mut self, b: &[u8]) -> bool {
        if self.fail_feed {
            return false;
        }
        self.bytes.extend_from_slice(b);
        true
    }
    fn finalize(&mut self, size: u32, sha: &[u8; 32]) -> bool {
        if self.bytes.len() as u32 != size {
            return false;
        }
        let d = Sha256::digest(&self.bytes);
        if d[..] != sha[..] {
            return false;
        }
        self.finalized = Some((size, *sha));
        true
    }
}

const GW: [u8; 6] = [2, 2, 2, 2, 2, 2];
const ME: u8 = 122;

fn armed_session(image: &[u8]) -> (LeafSession, [u8; 32]) {
    let sha: [u8; 32] = Sha256::digest(image).into();
    let mut s = LeafSession::new();
    s.arm(7, 99, image.len() as u32, sha, GW, 1_000);
    (s, sha)
}

fn feed_all(
    s: &mut LeafSession,
    image: &[u8],
    sink: &mut VecSink,
) -> Vec<LeafAction> {
    let mut win = vec![0u8; WINDOW_BYTES];
    let mut out = [0u8; 64];
    let total = total_chunks(image.len() as u32);
    let mut actions = Vec::new();
    for seq in 0..total {
        let off = seq as usize * CHUNK_PAYLOAD;
        let end = (off + CHUNK_PAYLOAD).min(image.len());
        let a = s.on_data(
            ME, 7, seq as u16, &image[off..end], GW, ME, 2_000, &mut win, sink, &mut out,
        );
        actions.push(a);
    }
    actions
}

#[test]
fn small_image_end_to_end() {
    // 3 chunks (fits one window): feed all, expect finalize-ack then Complete.
    let image: Vec<u8> = (0..CHUNK_PAYLOAD * 2 + 57).map(|i| i as u8).collect();
    let (mut s, _sha) = armed_session(&image);
    let mut sink = VecSink::new();
    let actions = feed_all(&mut s, &image, &mut sink);
    // last chunk completes the (single) window -> finalize-ack Nak
    assert!(matches!(actions.last(), Some(LeafAction::Nak(n)) if *n > 0));
    assert!(sink.finalized.is_some(), "sink verified + staged");
    assert_eq!(sink.bytes, image, "bytes written in order");
    // the finalize-ack window: after the repeats, Complete surfaces
    let mut out = [0u8; 64];
    let mut now = 2_000;
    let mut complete = None;
    for _ in 0..16 {
        now += LEAF_IDLE_NAK_MS + 1;
        match s.tick(ME, now, &mut out) {
            LeafAction::Complete { build } => {
                complete = Some(build);
                break;
            }
            LeafAction::Nak(_) | LeafAction::None => {}
            a => panic!("unexpected {a:?}"),
        }
    }
    assert_eq!(complete, Some(99));
    assert!(!s.is_active());
}

#[test]
fn multi_window_advances_and_acks() {
    // 65 chunks = two windows (64 + 1).
    let image: Vec<u8> = (0..CHUNK_PAYLOAD * 64 + 10).map(|i| (i % 251) as u8).collect();
    let (mut s, _) = armed_session(&image);
    let mut sink = VecSink::new();
    let actions = feed_all(&mut s, &image, &mut sink);
    // chunk 63 completes window 0 -> advance-ack; chunk 64 completes window 1 -> finalize-ack
    let naks = actions.iter().filter(|a| matches!(a, LeafAction::Nak(_))).count();
    assert_eq!(naks, 2, "one advance-ack + one finalize-ack");
    assert_eq!(sink.bytes, image);
    // the advance-ack was a valid all-zero OTAN for window base 0
}

#[test]
fn stale_chunk_reacks_completed_window() {
    let image: Vec<u8> = (0..CHUNK_PAYLOAD * 64 + 10).map(|i| (i % 251) as u8).collect();
    let (mut s, _) = armed_session(&image);
    let mut sink = VecSink::new();
    let _ = feed_all(&mut s, &image, &mut sink);
    // gateway resends chunk 3 (window 0, already advanced): expect a re-ack
    let mut win = vec![0u8; WINDOW_BYTES];
    let mut out = [0u8; 64];
    let off = 3 * CHUNK_PAYLOAD;
    // NOTE: session is in finalize phase; a stale chunk still within the live
    // session re-acks its window (gateway missed our advance-ack)
    let a = s.on_data(
        ME, 7, 3, &image[off..off + CHUNK_PAYLOAD], GW, ME, 3_000, &mut win, &mut sink, &mut out,
    );
    match a {
        LeafAction::Nak(n) => {
            match parse_ota_frame(&out[..n]) {
                Some(OtaFrame::Nak { origin, session, window_base, bitmap }) => {
                    assert_eq!((origin, session, window_base), (ME, 7, 0));
                    assert!(bitmap.iter().all(|&b| b == 0), "all-zero = ack");
                }
                other => panic!("expected OTAN, got {other:?}"),
            }
        }
        other => panic!("expected re-ack, got {other:?}"),
    }
}

#[test]
fn gap_naks_and_stall_discard() {
    let image: Vec<u8> = (0..CHUNK_PAYLOAD * 3).map(|i| i as u8).collect();
    let (mut s, _) = armed_session(&image);
    let mut sink = VecSink::new();
    let mut win = vec![0u8; WINDOW_BYTES];
    let mut out = [0u8; 64];
    // deliver only chunk 1 (gap at 0 and 2)
    let off = CHUNK_PAYLOAD;
    let _ = s.on_data(ME, 7, 1, &image[off..off * 2], GW, ME, 2_000, &mut win, &mut sink, &mut out);
    // idle tick -> gap NAK naming the missing bits
    let a = s.tick(ME, 2_000 + LEAF_IDLE_NAK_MS + 1, &mut out);
    match a {
        LeafAction::Nak(n) => match parse_ota_frame(&out[..n]) {
            Some(OtaFrame::Nak { bitmap, .. }) => {
                let m = u64::from_le_bytes(bitmap.try_into().unwrap());
                assert_eq!(m, 0b101, "chunks 0 and 2 missing");
            }
            other => panic!("expected OTAN, got {other:?}"),
        },
        other => panic!("expected gap NAK, got {other:?}"),
    }
    // stall long enough -> discard
    let a = s.tick(ME, 3_000 + LEAF_PROGRESS_STALL_MS, &mut out);
    assert_eq!(a, LeafAction::Abort);
    assert!(!s.is_active());
}

#[test]
fn wrong_gateway_and_wrong_lengths_ignored() {
    let image: Vec<u8> = (0..CHUNK_PAYLOAD * 2).map(|i| i as u8).collect();
    let (mut s, _) = armed_session(&image);
    let mut sink = VecSink::new();
    let mut win = vec![0u8; WINDOW_BYTES];
    let mut out = [0u8; 64];
    let spoof = [9u8; 6];
    assert_eq!(
        s.on_data(ME, 7, 0, &image[..CHUNK_PAYLOAD], spoof, ME, 2_000, &mut win, &mut sink, &mut out),
        LeafAction::None,
        "chunks from a different MAC than the session's gateway are ignored"
    );
    assert_eq!(
        s.on_data(ME, 7, 0, &image[..CHUNK_PAYLOAD - 1], GW, ME, 2_000, &mut win, &mut sink, &mut out),
        LeafAction::None,
        "short non-final chunk ignored"
    );
    assert!(sink.bytes.is_empty());
}

#[test]
fn evaluate_meta_rejections() {
    let s = LeafSession::new();
    let m = b"999|1234|0000000000000000000000000000000000000000000000000000000000000000";
    assert_eq!(
        s.evaluate_meta(5, 1, m, &[0u8; 64], ME, 1, 0, 1 << 20),
        MetaVerdict::NotForUs
    );
    assert_eq!(
        s.evaluate_meta(ME, 1, m, &[0u8; 64], ME, 1, 0, 1 << 20),
        MetaVerdict::BadSignature,
        "a zero signature never verifies against the baked pubkey"
    );
}

#[test]
fn failed_flash_write_aborts() {
    let image: Vec<u8> = (0..CHUNK_PAYLOAD).map(|i| i as u8).collect();
    let (mut s, _) = armed_session(&image);
    let mut sink = VecSink::new();
    sink.fail_feed = true;
    let mut win = vec![0u8; WINDOW_BYTES];
    let mut out = [0u8; 64];
    let a = s.on_data(ME, 7, 0, &image, GW, ME, 2_000, &mut win, &mut sink, &mut out);
    assert_eq!(a, LeafAction::Abort);
    assert!(!s.is_active(), "good slot intact, session gone");
}

// ---- FULL SIGNED transfer (de-risks the cross-arch mesh-OTA bench) ----------
// The tests above drive arm()->transfer (crypto bypassed) and evaluate_meta's
// REJECTION paths. This one composes the WHOLE leaf pipeline the bench will
// exercise: a genuinely Ed25519-signed manifest -> verify -> gate -> arm ->
// windowed OTAD transfer -> readback-SHA finalize -> Complete. It uses a TEST
// key (not the baked production key — that needs the private half), which is
// exactly the variable a test should substitute; every other step is the real
// production path. If sign/verify/gate/transfer/finalize don't compose, this
// fails in software instead of on the multi-node bench.
use ed25519_compact::{KeyPair, Seed};
use ota_proto::{gate, verify_signature_with, Announce};

#[test]
fn genuinely_signed_image_transfers_and_finalizes() {
    // A test image + its true SHA-256.
    let image: Vec<u8> = (0..CHUNK_PAYLOAD * 3 + 40).map(|i| (i * 7 % 251) as u8).collect();
    let sha: [u8; 32] = Sha256::digest(&image).into();
    let mut sha_hex = String::new();
    for b in sha {
        sha_hex.push_str(&format!("{b:02x}"));
    }
    let build = 999_999u32;
    let manifest = format!("{build}|{}|{sha_hex}", image.len());

    // Sign it with a deterministic TEST keypair (fixed seed).
    let kp = KeyPair::from_seed(Seed::from_slice(&[42u8; 32]).unwrap());
    let sig: [u8; 64] = *kp.sk.sign(manifest.as_bytes(), None);
    let pubkey: [u8; 32] = *kp.pk;

    // --- the leaf's exact accept sequence, with the test key for verify ---
    assert!(
        verify_signature_with(&pubkey, manifest.as_bytes(), &sig),
        "genuine signature verifies"
    );
    let ann = Announce::from_signed(manifest.as_bytes(), &sig).expect("manifest parses");
    assert_eq!(ann.build, build);
    assert_eq!(ann.size, image.len() as u32);
    assert_eq!(ann.sha256, sha);
    // anti-rollback: newer than running (1), above floor (0), fits the slot.
    assert!(gate(ann.build, ann.size, 1, 0, 1 << 20).is_ok(), "fresh image passes the gate");

    // --- arm + drive the transfer + finalize (the production machine) ---
    let mut s = LeafSession::new();
    s.arm(7, ann.build, ann.size, ann.sha256, GW, 1_000);
    let mut sink = VecSink::new();
    let actions = feed_all(&mut s, &image, &mut sink);
    assert!(
        matches!(actions.last(), Some(LeafAction::Nak(n)) if *n > 0),
        "final window -> finalize-ack"
    );
    assert!(sink.finalized.is_some(), "readback SHA matched the signed manifest -> staged");
    assert_eq!(sink.bytes, image, "the exact signed image landed in the slot");

    // the finalize-ack window drains to Complete with the manifest build.
    let mut out = [0u8; 64];
    let mut now = 2_000u64;
    let mut done = None;
    for _ in 0..16 {
        now += LEAF_IDLE_NAK_MS + 1;
        if let LeafAction::Complete { build } = s.tick(ME, now, &mut out) {
            done = Some(build);
            break;
        }
    }
    assert_eq!(done, Some(build), "Complete carries the signed manifest's build");
    assert!(!s.is_active());
}

#[test]
fn a_wrong_key_signature_never_accepts() {
    // The security property the bench cannot exhaustively prove: a manifest
    // signed by the WRONG key fails verify -> no arm, no flash. (evaluate_meta
    // uses the baked key; here we show verify_signature_with rejects a
    // foreign-key signature over an otherwise-valid manifest.)
    let manifest = b"999999|1024|00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";
    let attacker = KeyPair::from_seed(Seed::from_slice(&[1u8; 32]).unwrap());
    let victim = KeyPair::from_seed(Seed::from_slice(&[2u8; 32]).unwrap());
    let sig: [u8; 64] = *attacker.sk.sign(manifest, None);
    // verified against the VICTIM's key (what the leaf would trust): rejected.
    assert!(!verify_signature_with(&*victim.pk, manifest, &sig));
}

// ---- #124: a deterministic refusal is remembered (the mesh twin of ota_http's LAST_REFUSED_BUILD) ----
// A sink that can fail a window or the finalize, and says whether the failure was a refusal of THIS image
// (bad magic, wrong chip, overruns the slot, SHA mismatch, descriptor gate) or a transient one (flash busy,
// I/O error). Only the first kind may latch; a transient abort must be accepted again on the next offer.
struct FailingSink {
    fail_feed: bool,
    fail_final: bool,
    ground: Option<RefusalGround>,
}
impl ImageSink for FailingSink {
    fn feed_window(&mut self, _b: &[u8]) -> bool {
        !self.fail_feed
    }
    fn finalize(&mut self, _size: u32, _sha: &[u8; 32]) -> bool {
        !self.fail_final
    }
    fn refusal(&self) -> Option<RefusalGround> {
        self.ground
    }
}

const TEST_SEED: [u8; 32] = [42u8; 32];
const RUNNING: u32 = 1_000;

fn signed(build: u32, image: &[u8]) -> (Vec<u8>, [u8; 64]) {
    let sha: [u8; 32] = Sha256::digest(image).into();
    let mut hex = String::new();
    for b in sha {
        hex.push_str(&format!("{b:02x}"));
    }
    let manifest = format!("{build}|{}|{hex}", image.len()).into_bytes();
    let kp = KeyPair::from_seed(Seed::from_slice(&TEST_SEED).unwrap());
    let sig: [u8; 64] = *kp.sk.sign(&manifest, None);
    (manifest, sig)
}

fn offer(s: &LeafSession, session: u16, build: u32, image: &[u8]) -> MetaVerdict {
    let kp = KeyPair::from_seed(Seed::from_slice(&TEST_SEED).unwrap());
    let (m, sig) = signed(build, image);
    s.evaluate_meta_with(&kp.pk, ME, session, &m, &sig, ME, RUNNING, RUNNING, 1 << 20)
}

/// Arm a session for `build` over `image`, feed one chunk-sized image, and return the action of its only window.
fn run_one_window(s: &mut LeafSession, build: u32, image: &[u8], sink: &mut FailingSink) -> LeafAction {
    let sha: [u8; 32] = Sha256::digest(image).into();
    s.arm(7, build, image.len() as u32, sha, GW, 1_000);
    let mut win = vec![0u8; WINDOW_BYTES];
    let mut out = [0u8; 64];
    s.on_data(ME, 7, 0, image, GW, ME, 2_000, &mut win, sink, &mut out)
}

fn img() -> Vec<u8> {
    (0..CHUNK_PAYLOAD).map(|i| (i % 253) as u8).collect()
}

#[test]
fn a_refused_window_latches_its_build_and_the_same_build_is_then_declined() {
    let image = img();
    let mut s = LeafSession::new();
    let mut sink = FailingSink { fail_feed: true, fail_final: false, ground: Some(RefusalGround::DescriptorGate) };
    assert_eq!(run_one_window(&mut s, 1_001, &image, &mut sink), LeafAction::Abort);
    assert_eq!(s.refused_build(), Some(1_001));
    assert_eq!(offer(&s, 8, 1_001, &image), MetaVerdict::Refused { build: 1_001 });
}

#[test]
fn a_refused_finalize_latches_its_build() {
    let image = img();
    let mut s = LeafSession::new();
    let mut sink = FailingSink { fail_feed: false, fail_final: true, ground: Some(RefusalGround::DescriptorGate) };
    assert_eq!(run_one_window(&mut s, 1_002, &image, &mut sink), LeafAction::Abort);
    assert_eq!(s.refused_build(), Some(1_002));
    assert_eq!(offer(&s, 8, 1_002, &image), MetaVerdict::Refused { build: 1_002 });
}

#[test]
fn another_build_is_still_accepted_after_a_refusal() {
    let image = img();
    let mut s = LeafSession::new();
    let mut sink = FailingSink { fail_feed: true, fail_final: false, ground: Some(RefusalGround::DescriptorGate) };
    run_one_window(&mut s, 1_001, &image, &mut sink);
    assert!(matches!(offer(&s, 8, 1_003, &image), MetaVerdict::Accept { build: 1_003, .. }));
}

#[test]
fn a_transient_window_failure_does_not_latch_and_the_build_is_accepted_again() {
    let image = img();
    let mut s = LeafSession::new();
    let mut sink = FailingSink { fail_feed: true, fail_final: false, ground: None };
    assert_eq!(run_one_window(&mut s, 1_001, &image, &mut sink), LeafAction::Abort);
    assert_eq!(s.refused_build(), None);
    assert!(matches!(offer(&s, 8, 1_001, &image), MetaVerdict::Accept { build: 1_001, .. }));
}

#[test]
fn a_transient_finalize_failure_does_not_latch() {
    let image = img();
    let mut s = LeafSession::new();
    let mut sink = FailingSink { fail_feed: false, fail_final: true, ground: None };
    assert_eq!(run_one_window(&mut s, 1_001, &image, &mut sink), LeafAction::Abort);
    assert_eq!(s.refused_build(), None);
    assert!(matches!(offer(&s, 8, 1_001, &image), MetaVerdict::Accept { .. }));
}

#[test]
fn a_stall_or_deadline_abort_never_latches() {
    let image = img();
    let sha: [u8; 32] = Sha256::digest(&image).into();
    let mut out = [0u8; 64];
    // stall: no chunk ever arrives
    let mut s = LeafSession::new();
    s.arm(7, 1_001, image.len() as u32, sha, GW, 1_000);
    assert_eq!(s.tick(ME, 1_000 + LEAF_FIRST_CHUNK_GRACE_MS + 1, &mut out), LeafAction::Abort);
    assert_eq!(s.refused_build(), None);
    // deadline: far past the session maximum
    let mut s = LeafSession::new();
    s.arm(7, 1_001, image.len() as u32, sha, GW, 1_000);
    assert_eq!(s.tick(ME, 1_000 + LEAF_SESSION_MAX_MS + 1, &mut out), LeafAction::Abort);
    assert_eq!(s.refused_build(), None);
}

#[test]
fn the_latch_survives_the_session_being_discarded() {
    let image = img();
    let mut s = LeafSession::new();
    let mut sink = FailingSink { fail_feed: true, fail_final: false, ground: Some(RefusalGround::DescriptorGate) };
    run_one_window(&mut s, 1_001, &image, &mut sink);
    assert!(!s.is_active(), "the session is gone");
    assert_eq!(s.refused_build(), Some(1_001), "the memory of the refusal is not");
}

#[test]
fn arming_a_different_build_clears_the_latch() {
    let image = img();
    let sha: [u8; 32] = Sha256::digest(&image).into();
    let mut s = LeafSession::new();
    let mut sink = FailingSink { fail_feed: true, fail_final: false, ground: Some(RefusalGround::DescriptorGate) };
    run_one_window(&mut s, 1_001, &image, &mut sink);
    s.arm(9, 1_004, image.len() as u32, sha, GW, 5_000);
    assert_eq!(s.refused_build(), None);
}

#[test]
fn a_later_refusal_replaces_the_earlier_one() {
    let image = img();
    let mut s = LeafSession::new();
    let mut sink = FailingSink { fail_feed: true, fail_final: false, ground: Some(RefusalGround::DescriptorGate) };
    run_one_window(&mut s, 1_001, &image, &mut sink);
    run_one_window(&mut s, 1_005, &image, &mut sink);
    assert_eq!(s.refused_build(), Some(1_005));
    assert!(matches!(offer(&s, 8, 1_001, &image), MetaVerdict::Accept { .. }), "only the last refusal is kept");
}

#[test]
fn a_bad_signature_is_still_a_bad_signature_for_a_latched_build() {
    let image = img();
    let mut s = LeafSession::new();
    let mut sink = FailingSink { fail_feed: true, fail_final: false, ground: Some(RefusalGround::DescriptorGate) };
    run_one_window(&mut s, 1_001, &image, &mut sink);
    let (m, _good) = signed(1_001, &image);
    let kp = KeyPair::from_seed(Seed::from_slice(&TEST_SEED).unwrap());
    assert_eq!(
        s.evaluate_meta_with(&kp.pk, ME, 8, &m, &[0u8; 64], ME, RUNNING, RUNNING, 1 << 20),
        MetaVerdict::BadSignature
    );
}

#[test]
fn the_gate_speaks_before_the_latch() {
    let image = img();
    let mut s = LeafSession::new();
    let mut sink = FailingSink { fail_feed: true, fail_final: false, ground: Some(RefusalGround::DescriptorGate) };
    run_one_window(&mut s, 1_001, &image, &mut sink);
    let kp = KeyPair::from_seed(Seed::from_slice(&TEST_SEED).unwrap());
    let (m, sig) = signed(1_001, &image);
    // the running build is now newer than the latched one: anti-rollback rejects it, not the latch
    assert!(matches!(
        s.evaluate_meta_with(&kp.pk, ME, 8, &m, &sig, ME, 2_000, 2_000, 1 << 20),
        MetaVerdict::Rejected(_)
    ));
}

#[test]
fn evaluate_meta_with_the_baked_key_still_refuses_a_zero_signature() {
    let s = LeafSession::new();
    assert_eq!(
        s.evaluate_meta(ME, 1, b"1|2|00", &[0u8; 64], ME, 1, 0, 1 << 20),
        MetaVerdict::BadSignature
    );
}

#[test]
fn a_sink_that_does_not_say_never_latches() {
    // VecSink keeps the trait's default `refusal()`: a failed window must not make the leaf remember anything.
    let image = img();
    let sha: [u8; 32] = Sha256::digest(&image).into();
    let mut s = LeafSession::new();
    s.arm(7, 1_001, image.len() as u32, sha, GW, 1_000);
    let mut sink = VecSink::new();
    sink.fail_feed = true;
    let mut win = vec![0u8; WINDOW_BYTES];
    let mut out = [0u8; 64];
    let a = s.on_data(ME, 7, 0, &image, GW, ME, 2_000, &mut win, &mut sink, &mut out);
    assert_eq!(a, LeafAction::Abort);
    assert_eq!(s.refused_build(), None);
}

// ---- #130 r1 F1: only a ground judged on authenticated data may latch ------------------------------------
// The OTAM is signed; the chunks are not, and the gateway MAC check can be spoofed. A readback SHA mismatch,
// bad magic or a wrong chip on window 0 can come from one corrupted or injected chunk of a GENUINE signed
// build, so they must not pin the build. The overrun (judged against the signed size) and the descriptor
// gate (run only after the SHA matched the signed manifest) are judged on vouched-for data and still latch.

/// A sink that behaves like the firmware's in the one respect that matters here: it really hashes what it
/// was fed, and reports WHICH ground it refused on (magic on the first window, SHA at finalize, then the
/// descriptor gate once the SHA matched).
struct RealisticSink {
    bytes: Vec<u8>,
    ground: Option<RefusalGround>,
    descriptor_ok: bool,
    expect_magic: bool,
}
impl RealisticSink {
    fn new() -> Self {
        Self { bytes: Vec::new(), ground: None, descriptor_ok: true, expect_magic: true }
    }
}
impl ImageSink for RealisticSink {
    fn feed_window(&mut self, b: &[u8]) -> bool {
        if self.bytes.is_empty() && self.expect_magic && b.first() != Some(&0xE9) {
            self.ground = Some(RefusalGround::BadMagic);
            return false;
        }
        self.bytes.extend_from_slice(b);
        true
    }
    fn finalize(&mut self, size: u32, sha: &[u8; 32]) -> bool {
        if self.bytes.len() as u32 != size || Sha256::digest(&self.bytes)[..] != sha[..] {
            self.ground = Some(RefusalGround::ShaMismatch);
            return false;
        }
        if !self.descriptor_ok {
            self.ground = Some(RefusalGround::DescriptorGate);
            return false;
        }
        true
    }
    fn refusal(&self) -> Option<RefusalGround> {
        self.ground
    }
}

fn genuine_image() -> Vec<u8> {
    let mut v: Vec<u8> = (0..CHUNK_PAYLOAD * 3 + 40).map(|i| (i * 7 % 251) as u8).collect();
    v[0] = 0xE9;
    v
}

/// The whole genuine path: signed offer -> Accept -> arm -> chunks (optionally one flipped byte) -> action.
fn transfer(s: &mut LeafSession, build: u32, image: &[u8], flip_at: Option<usize>, sink: &mut RealisticSink) -> LeafAction {
    let kp = KeyPair::from_seed(Seed::from_slice(&TEST_SEED).unwrap());
    let (m, sig) = signed(build, image);
    let MetaVerdict::Accept { build, size, sha256 } =
        s.evaluate_meta_with(&kp.pk, ME, 7, &m, &sig, ME, RUNNING, RUNNING, 1 << 20)
    else {
        panic!("a genuine offer must be accepted");
    };
    s.arm(7, build, size, sha256, GW, 1_000);
    let mut wire = image.to_vec();
    if let Some(i) = flip_at {
        wire[i] ^= 0x55;
    }
    let mut win = vec![0u8; WINDOW_BYTES];
    let mut out = [0u8; 64];
    let mut last = LeafAction::None;
    for seq in 0..total_chunks(size) {
        let off = seq as usize * CHUNK_PAYLOAD;
        let end = (off + CHUNK_PAYLOAD).min(wire.len());
        last = s.on_data(ME, 7, seq as u16, &wire[off..end], GW, ME, 2_000, &mut win, sink, &mut out);
    }
    last
}

#[test]
fn one_corrupted_chunk_of_a_genuine_build_aborts_but_does_not_pin_it() {
    let image = genuine_image();
    let mut s = LeafSession::new();
    let mut sink = RealisticSink::new();
    let a = transfer(&mut s, 1_001, &image, Some(CHUNK_PAYLOAD + 9), &mut sink);
    assert_eq!(a, LeafAction::Abort, "the readback SHA mismatch aborts the session");
    assert_eq!(sink.ground, Some(RefusalGround::ShaMismatch));
    assert_eq!(s.refused_build(), None, "but a mismatch on unauthenticated bytes pins nothing");
    assert!(
        matches!(offer(&s, 8, 1_001, &image), MetaVerdict::Accept { build: 1_001, .. }),
        "the genuine re-offer of the same build is accepted"
    );
}

#[test]
fn a_bad_first_byte_on_window_zero_does_not_pin_the_build_either() {
    let image = genuine_image();
    let mut s = LeafSession::new();
    let mut sink = RealisticSink::new();
    let a = transfer(&mut s, 1_001, &image, Some(0), &mut sink); // the magic byte flipped in flight
    assert_eq!(a, LeafAction::Abort);
    assert_eq!(sink.ground, Some(RefusalGround::BadMagic));
    assert_eq!(s.refused_build(), None);
    assert!(matches!(offer(&s, 8, 1_001, &image), MetaVerdict::Accept { .. }));
}

#[test]
fn a_genuine_image_the_descriptor_gate_refuses_after_the_sha_matched_does_latch() {
    let image = genuine_image();
    let mut s = LeafSession::new();
    let mut sink = RealisticSink::new();
    sink.descriptor_ok = false;
    assert_eq!(transfer(&mut s, 1_001, &image, None, &mut sink), LeafAction::Abort);
    assert_eq!(sink.ground, Some(RefusalGround::DescriptorGate), "the SHA matched, the gate said no");
    assert_eq!(s.refused_build(), Some(1_001));
    assert_eq!(offer(&s, 8, 1_001, &image), MetaVerdict::Refused { build: 1_001 });
}

#[test]
fn the_latching_grounds_are_exactly_the_ones_judged_on_vouched_for_data() {
    use RefusalGround::*;
    for g in [BadMagic, WrongChip, ShaMismatch] {
        assert!(!g.latches(), "{g:?} is judged on received bytes");
    }
    for g in [Overrun, DescriptorGate] {
        assert!(g.latches(), "{g:?} is judged on the signed size / on SHA-verified bytes");
    }
}

#[test]
fn an_overrun_still_latches_through_the_leaf() {
    let image = img();
    let mut s = LeafSession::new();
    let mut sink = FailingSink { fail_feed: true, fail_final: false, ground: Some(RefusalGround::Overrun) };
    run_one_window(&mut s, 1_001, &image, &mut sink);
    assert_eq!(s.refused_build(), Some(1_001));
}

#[test]
fn bad_magic_and_wrong_chip_never_latch_through_the_leaf() {
    let image = img();
    for g in [RefusalGround::BadMagic, RefusalGround::WrongChip, RefusalGround::ShaMismatch] {
        let mut s = LeafSession::new();
        let mut sink = FailingSink { fail_feed: true, fail_final: false, ground: Some(g) };
        run_one_window(&mut s, 1_001, &image, &mut sink);
        assert_eq!(s.refused_build(), None, "{g:?}");
        let mut s = LeafSession::new();
        let mut sink = FailingSink { fail_feed: false, fail_final: true, ground: Some(g) };
        run_one_window(&mut s, 1_001, &image, &mut sink);
        assert_eq!(s.refused_build(), None, "{g:?} at finalize");
    }
}

// ---- follow-ups: the latch is keyed on (build, sha256) ----------------------------------------------------
#[test]
fn a_resigned_image_with_the_same_build_number_is_not_refused() {
    let image = genuine_image();
    let mut other = image.clone();
    other[100] ^= 1; // a different image, same build number, its own signature
    let mut s = LeafSession::new();
    let mut sink = RealisticSink::new();
    sink.descriptor_ok = false;
    transfer(&mut s, 1_001, &image, None, &mut sink);
    assert_eq!(offer(&s, 8, 1_001, &image), MetaVerdict::Refused { build: 1_001 });
    assert!(matches!(offer(&s, 8, 1_001, &other), MetaVerdict::Accept { build: 1_001, .. }));
}

#[test]
fn arm_keeps_the_latch_only_for_the_same_build_and_image() {
    let image = genuine_image();
    let sha: [u8; 32] = Sha256::digest(&image).into();
    let mut other_sha = sha;
    other_sha[0] ^= 1;
    let mut s = LeafSession::new();
    let mut sink = RealisticSink::new();
    sink.descriptor_ok = false;
    transfer(&mut s, 1_001, &image, None, &mut sink);
    assert_eq!(s.refused_image(), Some((1_001, sha)));
    s.arm(9, 1_001, image.len() as u32, sha, GW, 5_000);
    assert_eq!(s.refused_image(), Some((1_001, sha)), "the same build and image: kept");
    s.arm(9, 1_001, image.len() as u32, other_sha, GW, 5_000);
    assert_eq!(s.refused_image(), None, "the same build, another image: cleared");
    let mut s = LeafSession::new();
    let mut sink = RealisticSink::new();
    sink.descriptor_ok = false;
    transfer(&mut s, 1_001, &image, None, &mut sink);
    s.arm(9, 1_002, image.len() as u32, sha, GW, 5_000);
    assert_eq!(s.refused_image(), None, "another build: cleared");
}
