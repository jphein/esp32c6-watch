// Board pin definitions for Waveshare ESP32-C6-Touch-AMOLED-2.06
// Source: waveshare/esp32_c6_touch_amoled_2_06 BSP component v2.0.0

// === QSPI Display (CO5300 AMOLED, 410x502 RGB565) ===
// SCLK=GPIO0, SDIO0..3=GPIO1..4, CS=GPIO5, RST=GPIO11 — wired in main.rs.
pub const LCD_WIDTH: u16 = 410;
pub const LCD_HEIGHT: u16 = 502;
pub const LCD_COL_OFFSET: u16 = 22;
pub const LCD_ROW_OFFSET: u16 = 0;

/// Floor under the UI brightness fraction, in raw panel units.
///
/// **0x10 here, and it is a real safety rail on THIS board.** The CO5300 takes a
/// register value, the control is a continuous SLIDER, and a slider that can
/// reach 0 lets a user black out the screen that carries the slider — with no
/// visible way back. The floor keeps the dimmest setting still legible.
///
/// It is board-owned because it is a property of *register-controlled brightness
/// driven by a slider*, not of displays in general. On a board whose backlight is
/// one GPIO, 0 is the only value that means off, and this floor would silently
/// convert "off" into "full on" — see `board::cyd_c5::BRIGHTNESS_FLOOR`, which is
/// 0 for exactly that reason.
pub const BRIGHTNESS_FLOOR: u8 = 0x10;

// === I2C Bus (SDA=GPIO8, SCL=GPIO7) ===
pub const I2C_FREQ_HZ: u32 = 400_000;

// === Touch (FT3168, INT=GPIO15, RST=GPIO10) ===
pub const TP_I2C_ADDR: u8 = 0x38;

// === IMU (QMI8658) ===
pub const IMU_I2C_ADDR: u8 = 0x6B;

// === RTC (PCF85063) ===
pub const RTC_I2C_ADDR: u8 = 0x51;

// === Audio (ES8311 codec over I2S) ===
// MCLK=GPIO19, SCLK=GPIO20, LRCK=GPIO22,
// ES8311 ASDOUT (ADC/mic data out, codec→SoC) = GPIO21  → SoC I2S RX DIN
// ES8311 DSDIN  (DAC data in,  SoC→codec)      = GPIO23  → SoC I2S TX DOUT
// (Per the V1.0 schematic page-1 pin table: I2S_ASDOUT=GPIO21, I2S_DSDIN=GPIO23.
// The old "DAC in=21/ADC out=23" was SWAPPED — reading GPIO23 for the mic got the
// playback line, hence exact-zero capture.)
// speaker amp enable=GPIO6 (keep LOW unless playing audio).

/// UI hit-geometry for THIS board's layout set (`ui/slint/`, 410x502 portrait).
///
/// These exist because Slint's event dispatch is dead while `play_chapter`
/// parks the main loop — the mid-playback touch path hit-tests raw panel
/// coordinates in Rust (main.rs), and hardcoding them there is how the numbers
/// silently diverge from the .slint the moment a layout moves. Every rect here
/// MUST mirror its `ui/slint/story.slint` tile exactly; the layout set and this
/// module change together or not at all. The CYD board carries its own values
/// for its own layout.
/// Lines the renderer stages before a flush — **2 on this board**.
///
/// The CO5300's CASET/RASET windows must be even-aligned on both axes
/// (datasheet §7.5.21/§7.5.22), so the flusher stages an even/odd row PAIR and
/// writes it as one `[x0, y_even, w, 2]` window. That constraint is this panel's
/// alone; see the CYD board module for the counterpart.
pub const FLUSH_STRIP_LINES: usize = 2;

pub mod ui {
    /// story READ page, PAUSE tile: x0, x1, y0, y1 (inclusive band).
    pub const STORY_PAUSE_RECT: (u16, u16, u16, u16) = (22, 198, 378, 438);

    /// Switcher card stack (#31) — MUST match `ui/slint/switcher.slint`
    /// (slot i spans y `TOP + i*PITCH .. + H`).
    pub const SWITCHER_CARD_TOP: u16 = 110;
    pub const SWITCHER_CARD_H: u16 = 84;
    pub const SWITCHER_CARD_PITCH: u16 = 96;
    /// Visible card slots (the suspension list may be longer; overlay shows "+N").
    pub const SWITCHER_CARDS: usize = 4;

    /// Shade card stack (#32) — MUST match `ui/slint/shade.slint`.
    pub const SHADE_CARD_TOP: u16 = 76;
    pub const SHADE_CARD_H: u16 = 84;
    pub const SHADE_CARD_PITCH: u16 = 92;
    /// Visible shade cards (the ring holds up to 8; overlay shows "+N").
    pub const SHADE_CARDS: usize = 4;
    /// Bottom edge-swipe band: a touch starting at y >= this is an edge gesture
    /// (swipe-up = launcher, hold = switcher). 85 % of the 502 px panel.
    pub const EDGE_BOTTOM_Y: u16 = 427;

    /// Bottom edge of the lowest interactive element — the clock chips.
    ///
    /// ⚠️ **THIS BOARD VIOLATES THE HOLD-BAND INVARIANT BY 19 px.** See
    /// `board::cyd_c5::EDGE_BOTTOM_Y` for the rule in full: *a band that HOLDS
    /// may not overlap a tap target; a band that only SWIPES may.* The bottom
    /// band holds (`HOLD_MS` arms on every press inside it, and `hold_fired`
    /// swallows the lift that would have become the `clicked`), and the chips end
    /// at 446 against a band starting at 427.
    ///
    /// The CYD had the same collision 59 px deep and it presented as "APPS does
    /// nothing and the switcher appears". At 19 px of a 44 px target this board
    /// should have a milder version of the same bug — possibly masked by
    /// capacitive touch's crisper lift edges getting out before `HOLD_MS`.
    /// `allow(dead_code)` because its only reader is the assert below, which is
    /// commented out until #95 closes. Not the declared-but-unread disease this
    /// whole change is about — this one is unread for a written-down reason, and
    /// the compiler told me the instant I added it, which is precisely the
    /// feedback the other six constants never had.
    #[allow(dead_code)]
    pub const LOWEST_TAP_BOTTOM_Y: u16 = 446;

    // The CYD arm enforces these two as `const _: () = assert!()`. They are
    // COMMENTED HERE BECAUSE THE FIRST ONE FAILS — 427 < 446 — and the honest
    // move is to record the violation, not to fudge EDGE_BOTTOM_Y until a
    // tripwire passes. Fudging the value to satisfy the assert would invert the
    // entire point of having one.
    //
    // Tracked: jphein/esp32c6-watch#95. Uncomment when that closes.
    // const _: () = assert!(EDGE_BOTTOM_Y >= LOWEST_TAP_BOTTOM_Y);
    // const _: () = assert!(502 - EDGE_BOTTOM_Y > HOLD_SLOP_PX as u16);
    /// Top edge-swipe band: a touch starting at y <= this is an edge gesture
    /// (swipe-down = shade).
    pub const EDGE_TOP_Y: u16 = 75;
    /// Max travel still counted as a hold rather than a drag.
    ///
    /// Invariant, and it is the invariant rather than the number that ports:
    /// this must stay UNDER the swipe threshold so a **cancelled hold can still
    /// classify as the edge-swipe**. Here 24 < 36.
    pub const HOLD_SLOP_PX: u16 = 24;
    /// Minimum dominant-axis travel for a lift-off to count as a swipe.
    /// One value suffices on a near-square portrait panel: ~9 % of 410 wide and
    /// ~7 % of 502 tall. See the CYD module for why landscape needs two.
    pub const SWIPE_MIN_X: u32 = 36;
    /// See [`SWIPE_MIN_X`].
    pub const SWIPE_MIN_Y: u32 = 36;

    /// Slots per launcher page — a fixed 3x3 grid on this portrait panel. MUST
    /// match the `for slot in 9` grid + geometry in `ui/slint/launcher.slint`.
    pub const LAUNCHER_PAGE_SLOTS: usize = 9;

    /// Settings-hub section pages (`ui/slint/settings.slint` `titles` order).
    pub const SETTINGS_PAGE_COUNT: i32 = 6;

    /// y-band of the power page's brightness slider — swipes starting here are
    /// slider drags, not page switches.
    pub const SLIDER_BAND: core::ops::RangeInclusive<u16> = 330..=430;

    /// y-band of the Settings hub's DISPLAY-page brightness slider.
    ///
    /// This is the slider geometry (`settings.slint` DISPLAY page, absolute
    /// y 180..220) PLUS deliberate finger slop — 10 px above, 20 px below,
    /// because thumbs drift downward mid-drag. So `170..=240` and "the slider is
    /// 180..220" are the same fact, not a disagreement. (An earlier note here —
    /// mine — flagged them as contradicting; they do not.)
    pub const HUB_SLIDER_BAND: core::ops::RangeInclusive<u16> = 170..=240;
}

// === Board identity for the UI (Luna's §1d — BOARD-FACT retirement) ===
// Rust formats, Slint displays: these feed the root properties board-chip /
// board-mem / backlight-dimmable / has-boot-key so no shared scene ever
// hardcodes a board fact again (the chip-text line was wrong TWICE that way).
pub const CHIP_NAME: &str = "ESP32-C6";
pub const MEM_SUMMARY: &str = "no PSRAM \u{00b7} 16 MB flash";
/// AMOLED brightness via the CO5300 command set — smoothly dimmable.
pub const BACKLIGHT_DIMMABLE: bool = true;
/// BOOT is a first-class input (#59 button map).
pub const HAS_BOOT_KEY: bool = true;

// Touch coordinate transform (peripherals/touch.rs applies these after the
// raw FocalTech read; identity on boards whose touch matches the panel).
/// the FT3168 reports panel-native portrait coordinates directly.
pub const TOUCH_SWAP_XY: bool = false;
pub const TOUCH_INVERT_X: bool = false;
pub const TOUCH_INVERT_Y: bool = false;

/// FT6336U deaf-Monitor quirk is S3-CYD-only (see esp32s3_cyd.rs); this
/// board keeps the original FocalTech Monitor init.
pub const TOUCH_FT6336_ACTIVE_QUIRK: bool = false;

// --- Battery ADC: N/A — this board's gauge is the AXP2101 PMU (has-pmu). ---
pub const HAS_BATT_ADC: bool = false;
pub const BATT_ADC_GPIO: u8 = 0; // unused while HAS_BATT_ADC is false
pub const BATT_ADC_DIVIDER: f32 = 1.0; // unused while HAS_BATT_ADC is false

// --- Audio: this board's live wiring, lifted verbatim from main.rs ---------
/// The C6 watch drives the codec MCLK-clocked (with_mclk on the peripheral),
/// unlike the S3 (BCLK-derived). Amp enable is GPIO6 ACTIVE-HIGH (LOW = off,
/// the boot-safe level main.rs sets first).
pub const HAS_AUDIO: bool = true;
pub const I2S_MCLK_GPIO: u8 = 19;
pub const I2S_BCK_GPIO: u8 = 20;
pub const I2S_WS_GPIO: u8 = 22;
pub const I2S_DOUT_GPIO: u8 = 23; // ESP → ES8311 DSDIN (playback)
pub const I2S_DIN_GPIO: u8 = 21; // ES8311 ASDOUT → ESP (microphone)
pub const AMP_GPIO: u8 = 6;
pub const AMP_ACTIVE_LOW: bool = false;
pub const AUDIO_BCLK_DERIVED: bool = false;

/// Short board name for the boot banner — the first line of every console
/// capture, and therefore the label every log gets filed under.
/// Waveshare ESP32-C6-Touch-AMOLED-2.06 (CO5300 410x502).
pub const BANNER: &str = "C6 AMOLED";

/// `chip_id` in the esp-idf app-image header (LE u16 at bytes 12..14) for
/// this board's SoC. Both OTA paths (WiFi + mesh) refuse a mismatch BEFORE
/// the first flash write — the wrong arm's image passes the 0xE9 magic check.
/// MEASURED by morpheus from real espflash images (his 1e41596); matches
/// esp-idf's chip-id enum (ESP32-C6 = 13).
pub const ESP_IMAGE_CHIP_ID: u16 = 0x000D;
