//! AOD pixel-shift schedule (#28).
//!
//! The always-on clock is a few bright glyphs held still for hours on an AMOLED, which is how
//! burn-in happens. The fix is to move the whole AOD scene a few pixels, slowly: the AOD repaints
//! once per minute anyway, so each repaint takes the next step of a walk over a
//! `(2 * RADIUS + 1)` square. The walk is a snake (row by row, direction alternating) and then the
//! same snake backwards, so there is never a jump: every minute moves at most one pixel on each
//! axis, every cell of the square is visited, and the period (96 minutes) divides the day (1440),
//! so midnight needs no special case.
#![no_std]

/// Largest shift on either axis, in pixels.
pub const RADIUS: i32 = 3;
const SIDE: u32 = (2 * RADIUS + 1) as u32;
const CELLS: u32 = SIDE * SIDE; // 49
/// Minutes before the walk repeats: out over all cells and back without repeating the two ends.
pub const PERIOD: u32 = 2 * (CELLS - 1); // 96

/// The `(dx, dy)` shift for this minute (any monotonically increasing minute count works; the
/// firmware passes the minute of the day).
pub fn shift(minute: u32) -> (i32, i32) {
    let p = minute % PERIOD;
    let i = if p < CELLS { p } else { PERIOD - p }; // there, then back
    let (row, k) = (i / SIDE, i % SIDE);
    let col = if row % 2 == 0 { k } else { SIDE - 1 - k }; // snake
    (col as i32 - RADIUS, row as i32 - RADIUS)
}
