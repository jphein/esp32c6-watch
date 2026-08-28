//! Board constants — **ES3C28P** ("Hosyond 2.8in ESP32-S3 Touchscreen"),
//! smol fleet node 162, sigil **eldritch-insignia** (id ALLOCATED; MAC fold 150).
//!
//! ⚠️ **SINGLE SOURCE**: every hardware fact here is LIFTED from
//! `smol:targets/s3-cyd/board-staging/board_es3c28p.rs`, which carries the full
//! provenance chain (vendor schematic → emberboy config.h → ESPHome → Rust on
//! glass → spike M1 on this exact unit) and the per-const hazards. Corrections
//! flow back to THAT file first — never fork the pin table; this module carries
//! only the subset the watch's board contract (src/drivers/panel.rs) consumes,
//! each with its citation line. Values re-checked against staging 2026-08-25.
//!
//! ⛔ FLASHING: the physical unit (serial 14:C1:9F:D1:C8:10) is owned by the
//! s3-cyd session — its bus carries a sealed same-model board differing in two
//! octets. All flashing routes through their serial-pinned guard or their GO.
//!
//! Toolchain: Xtensa — espup `+esp` toolchain, `xtensa-esp32s3-none-elf`,
//! build-std, and **opt-level 2 under fat LTO** (s/z crash LLVM; PORT-SCOPING
//! §6.1). See tools/build-s3.sh.

// === Display: ILI9341V, 240x320 native, driven 320x240 landscape ============
// board_es3c28p.rs: LCD_WIDTH/LCD_HEIGHT — logical landscape dims.
pub const LCD_WIDTH: u16 = 320;
pub const LCD_HEIGHT: u16 = 240;
// board_es3c28p.rs: LCD_COL_OFFSET/LCD_ROW_OFFSET — ILI9341 has the full
// 240x320 GRAM, no window offset in either orientation.
pub const LCD_COL_OFFSET: u16 = 0;
pub const LCD_ROW_OFFSET: u16 = 0;
// board_es3c28p.rs: PIN_LCD_DC = 46 (schematic + emberboy, board-class-verified).
pub const LCD_DC_GPIO: u8 = 46;
// board_es3c28p.rs: PIN_LCD_BACKLIGHT = 45, active HIGH.
pub const BACKLIGHT_GPIO: u8 = 45;
// board_es3c28p.rs: MADCTL_LANDSCAPE = 0x28 (human-verified on a sibling unit;
// 0x68 is the mirror trap), BGR order, INVERT_COLORS = true — the ILI9341V
// wants inversion ON where the C5's ST7789 wanted it OFF. Driver-side facts,
// recorded here so the panel bring-up does not re-derive them.
pub const MADCTL_LANDSCAPE: u8 = 0x28;
pub const LCD_COLOR_ORDER_BGR: bool = true;
pub const LCD_INVERT_COLORS: bool = true;
// board_es3c28p.rs: WS2812 status LED on GPIO42.
pub const WS2812_GPIO: u8 = 42;
// No SD slot on the shared display bus contract here: the ES3C28P's SD is its
// own concern and nothing in the watch touches it — no park-high needed (the
// C5's SD_CS_GPIO_PARK_HIGH exists because ITS SD shares the display bus).

// === I2C: a REAL bus with a REAL touch controller ===========================
// Unlike the C5 (whose I2C consts configure a bus that talks to nothing), this
// board has FT6336U cap touch at 0x38 on SDA=16/SCL=15 — same controller
// family and address as the C6's FT3168, which is why has-cap-touch is the
// FIRST capability this board should earn. Until that driver seam is proven on
// this chip the capability stays off and these are bring-up parameters only.
// board_es3c28p.rs: I2C_HZ = 100_000 (ESPHome-proven; NOT the C6's 400k).
pub const I2C_FREQ_HZ: u32 = 100_000;
// board_es3c28p.rs: I2C_ADDR_TOUCH = 0x38.
pub const TP_I2C_ADDR: u8 = 0x38;
// No IMU, no external RTC on this board — these satisfy main.rs's
// unconditional bring-up references and address NOTHING (the C5 precedent;
// the fake-bus shim answers for them). Never read these as hardware facts.
pub const IMU_I2C_ADDR: u8 = 0x6B;
pub const RTC_I2C_ADDR: u8 = 0x51;

// === UI hit-geometry =========================================================
/// PLACEHOLDERS: the S3 CYD is 320x240 landscape like the C5, so Luna's
/// `ui/cyd/` layout set is the intended scene root — but no layout pass has
/// RUN against this panel, so every rect here is zeros/C5-values pending that
/// pass (same discipline as the C5's own placeholder phase).
pub mod ui {
    pub const STORY_PAUSE_RECT: (u16, u16, u16, u16) = (0, 0, 0, 0);
    // C5 values as stand-ins — same 320x240 landscape, same ui/cyd scene set.
    // Confirm against the S3's own layout pass before trusting a swipe-kill.
    pub const SWITCHER_CARD_TOP: u16 = 40;
    pub const SWITCHER_CARD_H: u16 = 52;
    pub const SWITCHER_CARD_PITCH: u16 = 58;
    pub const SWITCHER_CARDS: usize = 3;
    pub const SHADE_CARD_TOP: u16 = 38;
    pub const SHADE_CARD_H: u16 = 60;
    pub const SHADE_CARD_PITCH: u16 = 66;
    pub const SHADE_CARDS: usize = 3;

    // Navigation geometry (gating's shared shell needs these on every board).
    // The S3 CYD is 320x240 landscape, the same panel geometry as the CYD-C5,
    // so it carries the C5's values. SLIDER_BAND/HUB_SLIDER_BAND are retired on
    // this panel (empty `1..=0` range), same reasoning as the C5.
    pub const EDGE_TOP_Y: u16 = 44;
    pub const EDGE_BOTTOM_Y: u16 = 214;
    pub const HOLD_SLOP_PX: u16 = 18;
    pub const LAUNCHER_PAGE_SLOTS: usize = 8;
    pub const SETTINGS_PAGE_COUNT: i32 = 5;
    pub const SLIDER_BAND: core::ops::RangeInclusive<u16> = 1..=0;
    pub const HUB_SLIDER_BAND: core::ops::RangeInclusive<u16> = 1..=0;
}

// === Board identity for the UI (Luna's §1d — BOARD-FACT retirement) ===
// Rust formats, Slint displays: these feed the root properties board-chip /
// board-mem / backlight-dimmable / has-boot-key so no shared scene ever
// hardcodes a board fact again (the chip-text line was wrong TWICE that way).
pub const CHIP_NAME: &str = "ESP32-S3";
pub const MEM_SUMMARY: &str = "8 MB PSRAM \u{00b7} 16 MB flash";
pub const BANNER: &str = "S3 CYD";
/// Backlight duty floor. ⚠️ UNVERIFIED — pending S3 glass check. Set conservatively
/// to the C6's 0x10 (a too-low floor on a panel that latches off dark reads as
/// bricked; too-high is merely dim). The S3 owner lowers it with panel evidence.
pub const BRIGHTNESS_FLOOR: u8 = 0x10;
/// Renderer flush strip height. The S3 uses TwoLineFlusher (grep-measured: main
/// constructs it unconditionally), so 2 — checked by the slint_platform const assert
/// `FLUSH_STRIP_LINES == BoardFlusher::LINES`.
pub const FLUSH_STRIP_LINES: usize = 2;
/// 8 MB octal PSRAM, registered as External at region 0 (has-psram is ON for the S3).
pub const PSRAM_BYTES: usize = 8 * 1024 * 1024;
/// LEDC exists on this chip (board_es3c28p.rs: PIN_LCD_BACKLIGHT 45, active high).
/// The watch's LEDC driver is NOT written yet — this is the hardware fact; the
/// driver catching up is tracked bring-up work.
pub const BACKLIGHT_DIMMABLE: bool = true;
/// GPIO0 BOOT is the entire button budget (BOARD.md).
pub const HAS_BOOT_KEY: bool = true;

// ⚠️ PAINT BUDGET IS NOT INHERITED: ui/cyd/geom.slint's 117-row band and the
// rules built on it are the C5's SPI arithmetic (61.4 ms full frame at 20 MHz).
// This board clocks its panel at 40 MHz (SPI_DISPLAY_HZ in board_es3c28p.rs),
// so the number is different — measure it during bring-up before treating any
// row constant as this board's fact (measured, never inherited).

// SPI clock for the display bus (drivers/spi_bus.rs). board_es3c28p.rs:
// SPI_DISPLAY_HZ = 40 MHz (ESPHome-proven on the board class). SPI_TOUCH_HZ
// exists only because the shared bus code names it — this board's touch is
// I2C (FT6336U); nothing selects the SPI touch lane and touch_cs is None.
pub const SPI_DISPLAY_HZ: u32 = 40_000_000;
pub const SPI_TOUCH_HZ: u32 = 2_500_000;

// Touch coordinate transform (peripherals/touch.rs applies these after the
// raw FocalTech read; identity on boards whose touch matches the panel).
/// board_es3c28p.rs TOUCH_SWAP_XY/INVERT_* — tested-beats-derived values
/// from the board class; the four-corner calibration on THIS unit may
/// refine them (s3-cyd bench step).
pub const TOUCH_SWAP_XY: bool = true;
pub const TOUCH_INVERT_X: bool = false;
pub const TOUCH_INVERT_Y: bool = true;

/// The FT6336U's Monitor mode is DEAF on this board class, and the chip
/// re-enters Monitor on its own — measured on this exact panel by the
/// emberburrito bench (burrito-fw/src/touch.rs: four self-re-arms in two
/// minutes with nobody touching the glass). So this board must init the
/// part Active (0xA5=0x00), pin it there (0x86=0x00), and put INT in
/// level/polling mode (0xA4=0x00) because main.rs gates `touch.poll()` on
/// the INT *level*. The C6's FT3168 keeps its original Monitor init.
pub const TOUCH_FT6336_ACTIVE_QUIRK: bool = true;

// --- Battery ADC (no PMU on this board — the divider IS the gauge) ---------
/// BAT_ADC on GPIO9 through a 2:1 divider (BOARD.md pin map). Feeds the same
/// battery_percent path the AXP2101 feeds on the C6. GPIO9 is a strapping-
/// adjacent pin on some S3 pinouts; on the ES3C28P it is dedicated BAT_ADC.
pub const HAS_BATT_ADC: bool = true;
pub const BATT_ADC_GPIO: u8 = 9;
pub const BATT_ADC_DIVIDER: f32 = 2.0;

// --- Audio (ES8311 + SC8002B 3 W amp — BOARD.md §Audio + emberburrito) -----
/// The codec already ACKs init over shared I²C (same chip as the C6). These
/// pins are the ES3C28P's I²S wiring; the silkscreen names data pins from the
/// CODEC's side, so DIN below is the MIC path (ES8311 ASDOUT → ESP) and DOUT
/// is PLAYBACK (ESP → ES8311 DSDIN).
pub const HAS_AUDIO: bool = true;
pub const I2S_MCLK_GPIO: u8 = 4; // DRIVEN since the option-B flip — see AUDIO_BCLK_DERIVED
pub const I2S_BCK_GPIO: u8 = 5;
pub const I2S_WS_GPIO: u8 = 7;
pub const I2S_DOUT_GPIO: u8 = 8; // ESP → ES8311 DSDIN (playback)
pub const I2S_DIN_GPIO: u8 = 6; // ES8311 ASDOUT → ESP (microphone)
/// SC8002B amp shutdown pin: **ACTIVE LOW — LOW = amp ON** (BOARD.md landmine;
/// inverted vs the C6's GPIO6). Logical-off must drive HIGH.
pub const AMP_GPIO: u8 = 1;
pub const AMP_ACTIVE_LOW: bool = true;
/// FLIPPED 2026-08-26 (was true): drive MCLK on GPIO4, MCLK-from-pin @16 kHz.
/// Provenance beats the original const: emberburrito's BCLK-derived choice is
/// by its own header NOT hardware-verified ("proves the API shapes and nothing
/// about the sound"), while the C6 runs this SAME ES8311 register sequence
/// MCLK-from-pin (0x3F) at 16 kHz ON GLASS today — and MCLK is physically
/// wired here (GPIO4). Preserves the 16 kHz story/STT/SFX pipeline whole.
/// If the S3's I2S0 MCLK fails to lock the codec on the bench, the fallback
/// is the BCLK-derived + 44100 + resample fork (bigger, riskier — last resort).
pub const AUDIO_BCLK_DERIVED: bool = false;

/// `chip_id` in the esp-idf app-image header (LE u16 at bytes 12..14) for
/// this board's SoC. Both OTA paths (WiFi + mesh) refuse a mismatch BEFORE
/// the first flash write — the wrong arm's image passes the 0xE9 magic check.
/// esp-idf chip-id enum (ESP32-S3 = 9) — the C6/C5 values were MEASURED
/// and align exactly with that enum, so this is enum-derived with high
/// confidence; confirm against a real S3 image at the bench (xxd bytes
/// 12..14 of espflash save-image output) before trusting a refusal.
pub const ESP_IMAGE_CHIP_ID: u16 = 0x0009;

// === PSRAM heap soundness (verified from source 2026-08-25) ===
// The main.rs octal-PSRAM fix is sound on both axes that could reboot-loop
// this board a second time:
//   1. MAPPING: the linked image carries esp_hal::psram::octal_spi_impl
//      (nm-confirmed); `soc_has_psram` auto-enables for the S3, no feature.
//   2. ATOMICS (board_es3c28p.rs L3 — radio heaps must never be PSRAM):
//      esp-radio 0.18's malloc_internal + InternalMemory route to
//      esp_alloc::InternalMemory, which requests the Internal capability, so
//      esp-alloc's alloc_caps(Internal) skips the External PSRAM region and
//      every radio buffer stays in SRAM regardless of registration order.
//   3. EFFECTIVENESS (the decisive axis — would the fix be a no-op?): Slint's
//      scene allocates via the GLOBAL allocator (Box/Vec), which esp-alloc
//      serves through alloc_caps(EnumSet::empty()). The region filter is
//      `capabilities.is_superset(empty)` — TRUE for every region — so the
//      first-fit walk considers the External PSRAM region too, in registration
//      order (add_region appends after the macro-registered internal pools).
//      A scene buffer that overflows the 64 KB internal pool falls through to
//      PSRAM. Confirmed in esp-alloc 0.10.0 source; without this the fix would
//      register PSRAM that nothing ever uses.
// Budget to watch, not a bug: internal heap is ~128 KB (64 main + 64
// reclaimed), all Internal, feeding radio + boot; Slint's bulk goes External.
// If radio ever exhausts internal it fails Internal-only (no PSRAM spill by
// design) — widen the internal pool at PSRAM's expense then. Not expected.
