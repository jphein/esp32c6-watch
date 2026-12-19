// Board pin definitions for Waveshare ESP32-C6-Touch-AMOLED-2.06
// Source: waveshare/esp32_c6_touch_amoled_2_06 BSP component v2.0.0

// === QSPI Display (CO5300 AMOLED, 410x502 RGB565) ===
// SCLK=GPIO0, SDIO0..3=GPIO1..4, CS=GPIO5, RST=GPIO11 — wired in main.rs.
pub const LCD_WIDTH: u16 = 410;
pub const LCD_HEIGHT: u16 = 502;
pub const LCD_COL_OFFSET: u16 = 22;
pub const LCD_ROW_OFFSET: u16 = 0;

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

    /// #95: tap targets inside the bottom HOLD band (`start_y >= EDGE_BOTTOM_Y`,
    /// 427). A hold may not START on one: a fired hold swallows the lift, so
    /// the tap would be stolen by the switcher. Rows are (page, x0, x1, y0, y1),
    /// inclusive like `STORY_PAUSE_RECT`; page -1 means every watchface page
    /// (0 clock, 1 sensors, 2 system, 3 power, 4 mesh). Each row MUST match the
    /// scene file it names: scene geometry and this table change together.
    pub const HOLD_EXCLUDE: &[(i32, u16, u16, u16, u16)] = &[
        // shell.slint `dots`: centred, 160 wide, y448, h44 (every page).
        (-1, 125, 284, 448, 491),
        // clock.slint chips row (CPU, GYRO, APPS): centred, 330 wide, y402, h44.
        (0, 40, 369, 402, 445),
        // power.slint REBOOT: centred 180 wide plus 8 px hit pad each side,
        // y410 with 8 px pad above, bottom edge at 446.
        (3, 107, 302, 402, 445),
    ];

    // Every row lies on the panel and is a real rect.
    const _: () = {
        let mut i = 0;
        while i < HOLD_EXCLUDE.len() {
            let (_, x0, x1, y0, y1) = HOLD_EXCLUDE[i];
            assert!(x0 <= x1 && y0 <= y1);
            assert!(x1 < super::LCD_WIDTH && y1 < super::LCD_HEIGHT);
            i += 1;
        }
    };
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

/// `chip_id` in the esp-idf app-image header (LE u16 at bytes 12..14) for
/// this board's SoC. Both OTA paths (WiFi + mesh) refuse a mismatch BEFORE
/// the first flash write — the wrong arm's image passes the 0xE9 magic check.
/// MEASURED by morpheus from real espflash images (his 1e41596); matches
/// esp-idf's chip-id enum (ESP32-C6 = 13).
pub const ESP_IMAGE_CHIP_ID: u16 = 0x000D;
