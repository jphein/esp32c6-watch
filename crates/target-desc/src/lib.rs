//! #349/#518: the 16-byte SMOL target descriptor, pure logic. Wire format is
//! `rust/clock/src/net/target.rs`'s, byte for byte (authoritative; this is a
//! port, not a fork). The firmware (`src/net/target_desc.rs`) keeps what is
//! board-specific: the embedded `SMOL_TARGET_DESC` static, `SELF`, the chip
//! id of the build and the log lines. Everything that decides lives here so
//! each branch has a host test (a deleted branch fails its row).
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
//! `compat` partitions into **0–99 = fleet**, **200+ = GUI flavor** (#518).
#![no_std]

/// Descriptor magic. "SMLT" has no proper border (no prefix is also a
/// suffix), which is what lets [`DescScan`]'s naive restart be exact.
pub const MAGIC: [u8; 4] = *b"SMLT";
/// Whole record length on the wire.
pub const DESC_LEN: usize = 16;
/// The descriptor FORMAT version this code emits and can read.
pub const DESC_VERSION: u8 = 1;

/// Chip ids — the #349 wire values (`net/target.rs` is authoritative).
pub const CHIP_UNKNOWN: u8 = 0;
pub const CHIP_ESP32C6: u8 = 2;
pub const CHIP_ESP32S3: u8 = 3;
pub const CHIP_ESP32C5: u8 = 4;

/// The GUI flavor's `compat` namespace floor (see the module doc). Everything
/// at or above this is a GUI-flavor image; everything below is fleet.
pub const GUI_COMPAT: u8 = 200;

/// The decoded identity of an image (or of this build).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TargetId {
    pub desc_version: u8,
    pub chip: u8,
    pub features: u16,
    pub compat: u8,
    pub min_from_compat: u8,
}

const fn fnv1a32(bytes: &[u8], len: usize) -> u32 {
    let mut h: u32 = 0x811c_9dc5;
    let mut i = 0;
    while i < len {
        h ^= bytes[i] as u32;
        h = h.wrapping_mul(0x0100_0193);
        i += 1;
    }
    h
}

impl TargetId {
    pub const fn encode(self) -> [u8; DESC_LEN] {
        let mut d = [0u8; DESC_LEN];
        d[0] = MAGIC[0];
        d[1] = MAGIC[1];
        d[2] = MAGIC[2];
        d[3] = MAGIC[3];
        d[4] = self.desc_version;
        d[5] = self.chip;
        d[6] = (self.features & 0xff) as u8;
        d[7] = (self.features >> 8) as u8;
        d[8] = self.compat;
        d[9] = self.min_from_compat;
        // d[10..12] reserved = 0
        let c = fnv1a32(&d, 12);
        d[12] = (c & 0xff) as u8;
        d[13] = ((c >> 8) & 0xff) as u8;
        d[14] = ((c >> 16) & 0xff) as u8;
        d[15] = ((c >> 24) & 0xff) as u8;
        d
    }
}

/// Decode a 16-byte candidate. `Some` iff magic + checksum hold. A version
/// newer than ours still DECODES (so the caller can name `DescVersion` as the
/// refusal instead of the misleading `Absent`).
pub fn decode(raw: &[u8]) -> Option<TargetId> {
    if raw.len() < DESC_LEN || raw[0..4] != MAGIC {
        return None;
    }
    let stored = u32::from_le_bytes([raw[12], raw[13], raw[14], raw[15]]);
    if stored != fnv1a32(raw, 12) {
        return None;
    }
    Some(TargetId {
        desc_version: raw[4],
        chip: raw[5],
        features: (raw[6] as u16) | ((raw[7] as u16) << 8),
        compat: raw[8],
        min_from_compat: raw[9],
    })
}

/// Why an image was judged unsuitable for THIS board. Terse stable labels —
/// they ride refusal log lines and (mesh path) the abort NAK reason.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TargetReject {
    /// No valid descriptor anywhere in the image. An image that will not say
    /// what it is for cannot be judged suitable (pre-#518 watch artifacts and
    /// hand-rolled images land here; monotonicity already blocks old builds).
    Absent,
    /// Two DIFFERENT checksummed records — an image that says two things is
    /// as unjudgeable as one that says nothing.
    Ambiguous,
    /// Descriptor format newer than ours — unreadable, therefore unjudgeable.
    DescVersion,
    /// Built for different silicon. The bootloader would catch this too, but
    /// only by boot-looping into rollback; here it is a diagnosis instead.
    Chip,
    /// A fleet-flavor image (`compat < GUI_COMPAT`) on a GUI board — right
    /// chip, wrong firmware family (#518's flavor hole, closed).
    FleetFlavor,
}

impl TargetReject {
    pub const fn label(self) -> &'static str {
        match self {
            TargetReject::Absent => "tgt-absent",
            TargetReject::Ambiguous => "tgt-ambiguous",
            TargetReject::DescVersion => "tgt-descver",
            TargetReject::Chip => "tgt-chip",
            TargetReject::FleetFlavor => "tgt-flavor",
        }
    }
}

/// The GUI board's suitability verdict on a fully-written image (`self_chip` is the
/// running build's chip id; the firmware's `SELF.chip`). Fleet
/// `decide()` rules 1–2 verbatim, plus the flavor rule; the fleet's compat
/// rule 3 is subsumed by it (any GUI-namespace image can install over any
/// GUI-namespace state today — revisit when the watch has a real persistent
/// migration to gate), and rule 4 (recovery-feature loss) is deferred with
/// it — a GUI image always claims both radios, see the board's own descriptor.
pub fn decide_gui(image: TargetId, self_chip: u8) -> Result<(), TargetReject> {
    if image.desc_version > DESC_VERSION {
        return Err(TargetReject::DescVersion);
    }
    if image.chip != self_chip {
        return Err(TargetReject::Chip);
    }
    if image.compat < GUI_COMPAT {
        return Err(TargetReject::FleetFlavor);
    }
    Ok(())
}

/// Incremental descriptor scanner: feed the image bytes IN ORDER (the HTTP
/// stream, or the mesh finalize's slot read-back), then [`verdict`]. Records
/// spanning feed boundaries are caught by carrying a `DESC_LEN - 1` tail.
///
/// [`verdict`]: DescScan::verdict
pub struct DescScan {
    tail: [u8; DESC_LEN - 1],
    tail_len: usize,
    found: Option<TargetId>,
    ambiguous: bool,
}

impl DescScan {
    pub const fn new() -> Self {
        Self {
            tail: [0; DESC_LEN - 1],
            tail_len: 0,
            found: None,
            ambiguous: false,
        }
    }

    fn note(&mut self, id: TargetId) {
        match self.found {
            None => self.found = Some(id),
            // The same record seen twice (tail overlap, or a genuine second
            // copy of identical bytes) is idempotent; a DIFFERENT one is not.
            Some(prev) if prev != id => self.ambiguous = true,
            _ => {}
        }
    }

    pub fn feed(&mut self, chunk: &[u8]) {
        // Scanned IN PLACE (no window copy, no chunk-size limit): a record that starts in the
        // carried tail and ends in this chunk is seen through a small stitch buffer (at most
        // 2 * (DESC_LEN - 1) = 30 bytes), every record that lies wholly inside the chunk is read
        // straight from the chunk, and the new tail is the last DESC_LEN - 1 bytes fed so far.
        let tl = self.tail_len;
        if tl > 0 && !chunk.is_empty() {
            let take = chunk.len().min(DESC_LEN - 1);
            let mut stitch = [0u8; 2 * (DESC_LEN - 1)];
            stitch[..tl].copy_from_slice(&self.tail[..tl]);
            stitch[tl..tl + take].copy_from_slice(&chunk[..take]);
            let len = tl + take;
            let mut i = 0;
            // only the starts inside the tail: a start in the chunk is the next loop's
            while i < tl && i + DESC_LEN <= len {
                if stitch[i..i + 4] == MAGIC {
                    if let Some(id) = decode(&stitch[i..i + DESC_LEN]) {
                        self.note(id);
                    }
                }
                i += 1;
            }
        }
        let mut i = 0;
        while i + DESC_LEN <= chunk.len() {
            if chunk[i..i + 4] == MAGIC {
                // decode() checks magic + checksum; a non-checksumming SMLT
                // (e.g. the checker's own constant) is simply not a record.
                if let Some(id) = decode(&chunk[i..i + DESC_LEN]) {
                    self.note(id);
                }
            }
            i += 1;
        }
        // Carry the last DESC_LEN - 1 bytes of (old tail + chunk).
        if chunk.len() >= DESC_LEN - 1 {
            self.tail.copy_from_slice(&chunk[chunk.len() - (DESC_LEN - 1)..]);
            self.tail_len = DESC_LEN - 1;
        } else {
            let total = tl + chunk.len();
            let keep = total.min(DESC_LEN - 1);
            let drop = total - keep; // bytes of the old tail that fall off
            let mut next = [0u8; DESC_LEN - 1];
            next[..tl - drop].copy_from_slice(&self.tail[drop..tl]);
            next[tl - drop..keep].copy_from_slice(chunk);
            self.tail = next;
            self.tail_len = keep;
        }
    }

    /// The scan's verdict over everything fed so far.
    pub fn verdict(&self) -> Result<TargetId, TargetReject> {
        if self.ambiguous {
            return Err(TargetReject::Ambiguous);
        }
        self.found.ok_or(TargetReject::Absent)
    }
}

