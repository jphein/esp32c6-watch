//! The AOD clock is nudged a few pixels on a slow cadence so a static bright glyph does not
//! burn into the AMOLED (#28). One row per property of the schedule.
use aod_shift::{shift, RADIUS};
use std::collections::{HashMap, HashSet};

const PERIOD: u32 = 96; // 49 cells there and 47 back

#[test] fn always_inside_the_radius() {
    for m in 0..3000 {
        let (x, y) = shift(m);
        assert!(x.abs() <= RADIUS && y.abs() <= RADIUS, "minute {m}: ({x},{y})");
    }
}
#[test] fn every_minute_moves_at_most_one_pixel_per_axis() {
    for m in 0..3000 {
        let (a, b) = (shift(m), shift(m + 1));
        assert!((a.0 - b.0).abs() <= 1 && (a.1 - b.1).abs() <= 1, "minute {m}: {a:?} -> {b:?}");
    }
}
#[test] fn the_walk_reaches_every_cell_of_the_square() {
    let cells: HashSet<_> = (0..PERIOD).map(shift).collect();
    assert_eq!(cells.len(), ((2 * RADIUS + 1) * (2 * RADIUS + 1)) as usize);
}
#[test] fn it_actually_moves_over_time() {
    let first = shift(0);
    assert!((1..20).any(|m| shift(m) != first), "stuck at {first:?}");
}
#[test] fn it_repeats_with_the_period() {
    for m in 0..500 { assert_eq!(shift(m), shift(m + PERIOD), "minute {m}"); }
}
#[test] fn a_day_wraps_without_a_jump() {
    // the caller passes minute-of-day, so the step from 1439 to 0 must be as small as any other
    let (a, b) = (shift(1439), shift(0));
    assert!((a.0 - b.0).abs() <= 1 && (a.1 - b.1).abs() <= 1, "{a:?} -> {b:?}");
}
#[test] fn it_does_not_dwell_at_a_corner() {
    // each of the 49 cells is held for 1 or 2 minutes of the 96 (the two ends once, the rest twice)
    let mut count = HashMap::new();
    for m in 0..PERIOD { *count.entry(shift(m)).or_insert(0u32) += 1; }
    assert!(count.values().all(|&c| c <= 2), "{count:?}");
}
