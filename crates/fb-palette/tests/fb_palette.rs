use fb_palette::*;

const BLACK: u16 = 0x0000;
const RED: u16 = 0xf800;

fn distinct_colours() -> [u16; SLOTS] {
    core::array::from_fn(|i| (i as u16 + 1) * 0x0841)
}

fn stored(p: &mut Palette, c: u16) -> u16 {
    let idx = p.index_of(c) as usize;
    p.entries()[idx]
}

fn full_palette() -> (Palette, [u16; SLOTS]) {
    let colours = distinct_colours();
    let mut p = Palette::new(colours[0]);
    for &c in &colours {
        p.index_of(c);
    }
    (p, colours)
}

#[test]
fn up_to_sixteen_colours_are_kept_exactly() {
    let (mut p, colours) = full_palette();
    for &c in colours.iter().rev() {
        assert_eq!(stored(&mut p, c), c);
    }
}

#[test]
fn a_seventeenth_colour_maps_to_the_nearest_without_evicting() {
    let mut colours = distinct_colours();
    colours[SLOTS - 1] = RED;
    let mut p = Palette::new(colours[0]);
    for &c in &colours {
        p.index_of(c);
    }
    let near_red = 0xf020;
    assert_eq!(stored(&mut p, near_red), RED);
    for &c in &colours {
        assert_eq!(stored(&mut p, c), c);
    }
}

#[test]
fn reset_frees_every_slot_and_forgets_the_last_lookup() {
    let (mut p, colours) = full_palette();
    let last = colours[SLOTS - 1];
    assert_eq!(stored(&mut p, last), last);

    p.reset_to(BLACK);

    assert_eq!(stored(&mut p, last), last);
    let fresh = 0x1234;
    assert_eq!(stored(&mut p, fresh), fresh);
    assert_eq!(p.index_of(BLACK), 0);
}

#[test]
fn packed_len_rounds_odd_pixel_counts_up() {
    for (pixels, bytes) in [(0, 0), (1, 1), (2, 1), (205 * 251, 25_728)] {
        assert_eq!(packed_len(pixels), bytes, "pixels={pixels}");
    }
}

#[test]
fn put_writes_one_pixel_without_touching_its_byte_neighbour() {
    for i in 0..6 {
        let mut buf = [0xa5u8; 3];
        let before: Vec<u8> = (0..6).map(|j| get(&buf, j)).collect();
        put(&mut buf, i, 0x3);
        for (j, &old) in before.iter().enumerate() {
            let want = if j == i { 0x3 } else { old };
            assert_eq!(get(&buf, j), want, "put at {i}, read {j}");
        }
    }
}

#[test]
fn fill_matches_pixel_by_pixel_writes_for_every_span_parity() {
    const N: usize = 11;
    for start in 0..=N {
        for end in start..=N {
            let mut got = [0xa5u8; packed_len(N)];
            let mut want = got;
            fill(&mut got, start, end, 0x7);
            for i in start..end {
                put(&mut want, i, 0x7);
            }
            assert_eq!(got, want, "span {start}..{end}");
        }
    }
}
