//! #349/#518: the 16-byte SMOL target descriptor, watch-side — emission and
//! the finalize-time suitability check the fleet has had since #349 and this
//! tree never grew. Wire format is `rust/clock/src/net/target.rs`'s, byte for
//! byte (that file is authoritative; this is a port, not a fork):
//!
//! ```text
//! off  size  field            meaning
//!  0    4    magic            "SMLT"
//!  4    1    desc_version     descriptor FORMAT version (1)
//!  5    1    chip             1=C3 · 2=C6 · 3=S3 · 4=C5; 0 = unknown
//!  6    2    features         u16 capability bitset (fleet FEAT_*)
//!  8    1    compat           persistent-state layout namespace + version
//!  9    1    min_from_compat  oldest running `compat` this image installs over
//! 10    2    reserved         0
//! 12    4    checksum         FNV-1a/32 over bytes 0..12
//! ```
//!
//! ## The flavor namespace (#518) — why `compat` is 200 here
//!
//! The descriptor is chip-scoped, and both flavors of a chip share the same
//! per-chip staged line (`smol/ota/staged/esp32s3`), so a chip-only check
//! lets a FLEET image onto a GUI board and vice versa. Both directions close
//! inside the existing wire format by partitioning the `compat` byte:
//! **0–99 = fleet** (currently `NVS_COMPAT = 1`), **200+ = GUI flavor**.
//!
//! - GUI images emit `compat = GUI_COMPAT (200)`, `min_from_compat = 200` —
//!   so a FLEET board refuses a GUI image through its *existing* rule 3
//!   (`running.compat (1) < image.min_from_compat (200)` → `CompatTooOld`),
//!   with zero fleet-side changes.
//! - [`decide_gui`] adds the mirror rule: an image whose `compat < 200` is a
//!   fleet-flavor image and is refused here.
//!
//! ## Why the check is at finalize, on the WRITTEN bytes
//!
//! Same reasoning as the fleet: the slot read-back is what the SHA gate
//! already does, it is transfer-order invariant (the mesh path writes NAK'd
//! windows out of order), and otadata is untouched at that point — a refusal
//! costs a download and nothing else. Before this module the watch leaf
//! checked **no descriptor at all**: the only thing between it and flashing a
//! wrong-architecture image was the numbering accident that watch builds are
//! epoch-scale while fleet builds are small integers. That is not a check.

use esp_println::println;

// The pure logic (codec, verdict, scanner) lives in the host-tested
// `target-desc` crate; this file keeps what is board-specific.
pub use target_desc::{
    decode, DescScan, TargetId, TargetReject, CHIP_ESP32C5, CHIP_ESP32C6, CHIP_ESP32S3,
    CHIP_UNKNOWN, DESC_LEN, DESC_VERSION, GUI_COMPAT, MAGIC,
};

/// Fleet FEAT_* bits this flavor truthfully claims: both radios are live on
/// every watch build (WiFi sessions + the SMOLv1 mesh).
const FEAT_WIFI: u16 = 1 << 0;
const FEAT_ESPNOW: u16 = 1 << 1;

/// This build's chip id, from the one `board-*` feature that selects it.
pub const SELF_CHIP: u8 = if cfg!(feature = "board-esp32s3-cyd") {
    CHIP_ESP32S3
} else if cfg!(feature = "board-cyd-c5") {
    CHIP_ESP32C5
} else {
    // board-waveshare-c6 — also the default feature set.
    CHIP_ESP32C6
};

/// What THIS image is — the emitted descriptor and [`decide_gui`]'s "running"
/// side are this one value.
pub const SELF: TargetId = TargetId {
    desc_version: DESC_VERSION,
    chip: SELF_CHIP,
    features: FEAT_WIFI | FEAT_ESPNOW,
    compat: GUI_COMPAT,
    min_from_compat: GUI_COMPAT,
};

/// The descriptor embedded in this image, for other boards (and our own
/// finalize check after an OTA) to read. `#[used]` + `no_mangle` keep it
/// through DCE; [`self_desc_present`] is the genuine runtime reference that
/// keeps `--gc-sections` honest — the fleet's exact arrangement.
#[used]
#[unsafe(no_mangle)]
pub static SMOL_TARGET_DESC: [u8; DESC_LEN] = SELF.encode();

/// Reads the embedded descriptor back and confirms it decodes to [`SELF`].
/// Called once on the OTA path; its real job is to be a runtime reference to
/// [`SMOL_TARGET_DESC`] so the linker cannot drop the bytes the guard needs.
pub fn self_desc_present() -> bool {
    let mut raw = [0u8; DESC_LEN];
    for (i, b) in raw.iter_mut().enumerate() {
        // Volatile so the read is not const-folded away with the reference.
        *b = unsafe { core::ptr::read_volatile(SMOL_TARGET_DESC.as_ptr().add(i)) };
    }
    decode(&raw) == Some(SELF)
}

// The WLED anti-lesson, kept from the fleet: the emitted bytes are decoded
// back at COMPILE time and compared field-by-field to the value the checker
// uses — a literal smuggled into either side fails the build rather than
// silently disabling the guard.
const _: () = {
    let d = SELF.encode();
    assert!(d[0] == MAGIC[0] && d[1] == MAGIC[1] && d[2] == MAGIC[2] && d[3] == MAGIC[3]);
    assert!(d[4] == DESC_VERSION);
    assert!(d[5] == SELF_CHIP);
    assert!(d[8] == GUI_COMPAT);
    assert!(d[9] == GUI_COMPAT);
    assert!(SELF_CHIP != CHIP_UNKNOWN);
    // The flavor namespace only works if we actually live in it.
    assert!(GUI_COMPAT >= 200);
};

/// The shared finalize gate both OTA paths call once the image bytes are all
/// seen: scan verdict → [`decide_gui`]. `Ok` = safe to flip otadata. Logs the
/// refusal with its stable label; the caller turns it into its own path's
/// refusal shape (`refused:` string / mesh abort).
pub fn gate_written_image(scan: &DescScan) -> Result<(), TargetReject> {
    let id = match scan.verdict() {
        Ok(id) => id,
        Err(why) => {
            println!("[OTA] target descriptor refusal: {}", why.label());
            return Err(why);
        }
    };
    if let Err(why) = decide_gui(id) {
        println!(
            "[OTA] image unsuitable ({}): chip={} compat={} (self: chip={} GUI_COMPAT={})",
            why.label(),
            id.chip,
            id.compat,
            SELF.chip,
            GUI_COMPAT
        );
        return Err(why);
    }
    Ok(())
}

/// The GUI board's suitability verdict on a fully-written image: the crate's
/// `decide_gui` with THIS build's chip.
pub fn decide_gui(image: TargetId) -> Result<(), TargetReject> {
    target_desc::decide_gui(image, SELF.chip)
}
