//! One row per rule of the expression face's model (#10). Nothing here claims how a glyph looks
//! on the panel: the rows pin the vocabulary, the table's shape, and the state machine's timing.
use emote::*;
use std::collections::HashSet;

const VOCAB: [&str; 21] = [
    "neutral", "happy", "laughing", "funny", "sad", "angry", "crying", "loving", "embarrassed", "surprised",
    "shocked", "thinking", "winking", "cool", "relaxed", "delicious", "kissy", "confident", "sleepy", "silly",
    "confused",
];

// ---- the vocabulary ---------------------------------------------------------------
#[test] fn the_vendor_vocabulary_parses_name_by_name() {
    for n in VOCAB { assert!(Emotion::parse(n).is_some(), "{n}"); }
}
#[test] fn every_emotion_round_trips_through_its_name() {
    for e in ALL { assert_eq!(Emotion::parse(e.name()), Some(e), "{e:?}"); }
}
#[test] fn all_lists_exactly_the_vocabulary_and_nothing_twice() {
    let names: HashSet<_> = ALL.iter().map(|e| e.name()).collect();
    assert_eq!(names, VOCAB.iter().copied().collect::<HashSet<_>>());
    assert_eq!(ALL.len(), 21);
}
#[test] fn parsing_ignores_ascii_case_and_surrounding_space() {
    assert_eq!(Emotion::parse("  Happy\n"), Emotion::parse("happy"));
    assert_eq!(Emotion::parse("LAUGHING"), Emotion::parse("laughing"));
    assert!(Emotion::parse("happy").is_some());
}
#[test] fn an_unknown_or_empty_name_is_none() {
    for s in ["", " ", "happ", "happy!", "robot_2", "😀", "neutral neutral"] { assert_eq!(Emotion::parse(s), None, "{s:?}"); }
}

// ---- the glyph table -------------------------------------------------------------------
#[test] fn every_emotion_has_its_own_glyph() {
    let g: HashSet<_> = ALL.iter().map(|e| e.glyph()).collect();
    assert_eq!(g.len(), ALL.len());
}
#[test] fn every_glyph_is_in_the_emoticon_block() {
    // U+1F600..=U+1F64F is the Emoticons block the noto color font covers for faces; a few faces
    // sit in the Supplemental block U+1F900..=U+1F9FF (thinking, delicious).
    for e in ALL {
        let c = e.glyph() as u32;
        assert!((0x1F600..=0x1F64F).contains(&c) || (0x1F900..=0x1F9FF).contains(&c), "{e:?} U+{c:X}");
    }
}
#[test] fn neutral_is_the_expressionless_face() {
    assert_eq!(Emotion::parse("neutral").unwrap().glyph(), '\u{1F636}');
}

// ---- the voice phase -> emotion table (voice.slint's voice-state ints) -----------------
#[test] fn the_voice_state_ints_map_to_phases() {
    // 0 idle · 1 listening · 2 sending · 3 result · 4 error · 5 connecting
    let p: Vec<_> = (0..=5).map(|n| VoicePhase::from_state(n).unwrap()).collect();
    assert_eq!(p.len(), 6);
    assert_eq!(p.iter().collect::<HashSet<_>>().len(), 6, "six different phases");
    assert_eq!(VoicePhase::from_state(6), None);
    assert_eq!(VoicePhase::from_state(-1), None);
}
#[test] fn each_phase_has_its_default_face() {
    let e = |n| VoicePhase::from_state(n).unwrap().emotion().name();
    assert_eq!(e(0), "neutral");
    assert_eq!(e(1), "neutral");
    assert_eq!(e(2), "thinking");
    assert_eq!(e(3), "happy");
    assert_eq!(e(4), "confused");
    assert_eq!(e(5), "thinking");
}

// ---- the state machine ---------------------------------------------------------------------
fn phase(n: i32) -> VoicePhase { VoicePhase::from_state(n).unwrap() }
fn name(f: &Face, now: u64) -> &'static str { f.tick(now).name() }

#[test] fn a_new_face_is_neutral() { assert_eq!(name(&Face::new(0), 0), "neutral"); }
#[test] fn a_phase_change_shows_that_phases_face() {
    let mut f = Face::new(0);
    f.on_phase(phase(2), 100);
    assert_eq!(name(&f, 100), "thinking");
    f.on_phase(phase(4), 200);
    assert_eq!(name(&f, 200), "confused");
}
#[test] fn a_cloud_emotion_beats_the_phase_face_and_then_lapses_exactly_at_the_hold() {
    let mut f = Face::new(0);
    f.on_phase(phase(3), 1_000);
    f.on_emotion("laughing", 2_000);
    assert_eq!(name(&f, 2_000), "laughing");
    assert_eq!(name(&f, 2_000 + HOLD_MS - 1), "laughing");
    assert_eq!(name(&f, 2_000 + HOLD_MS), "happy", "back to the result phase's own face");
}
#[test] fn a_newer_emotion_replaces_an_older_one_and_restarts_the_hold() {
    let mut f = Face::new(0);
    f.on_emotion("sad", 1_000);
    f.on_emotion("angry", 5_000);
    assert_eq!(name(&f, 5_000), "angry");
    assert_eq!(name(&f, 5_000 + HOLD_MS - 1), "angry");
    assert_eq!(name(&f, 5_000 + HOLD_MS), "neutral");
}
#[test] fn an_unknown_emotion_changes_nothing() {
    let mut f = Face::new(0);
    f.on_emotion("sad", 1_000);
    f.on_emotion("not-a-face", 2_000);
    assert_eq!(name(&f, 2_000), "sad");
    assert_eq!(name(&f, 1_000 + HOLD_MS), "neutral", "and it did not restart the hold either");
}
#[test] fn a_phase_change_drops_the_cloud_emotion() {
    let mut f = Face::new(0);
    f.on_emotion("loving", 1_000);
    f.on_phase(phase(1), 2_000);
    assert_eq!(name(&f, 2_000), "neutral");
}
#[test] fn the_same_phase_again_keeps_the_cloud_emotion() {
    let mut f = Face::new(0);
    f.on_phase(phase(3), 500);
    f.on_emotion("winking", 1_000);
    f.on_phase(phase(3), 2_000);
    assert_eq!(name(&f, 2_000), "winking");
}
#[test] fn idle_turns_sleepy_exactly_at_the_sleep_timeout() {
    let f = Face::new(10_000);
    assert_eq!(name(&f, 10_000 + SLEEP_MS - 1), "neutral");
    assert_eq!(name(&f, 10_000 + SLEEP_MS), "sleepy");
}
#[test] fn activity_restarts_the_sleep_timer() {
    let mut f = Face::new(0);
    f.on_activity(SLEEP_MS - 1);
    assert_eq!(name(&f, SLEEP_MS), "neutral");
    assert_eq!(name(&f, SLEEP_MS - 1 + SLEEP_MS), "sleepy");
}
#[test] fn leaving_and_returning_to_idle_restarts_the_sleep_timer() {
    let mut f = Face::new(0);
    f.on_phase(phase(1), 30_000);
    f.on_phase(phase(0), 40_000);
    assert_eq!(name(&f, 40_000 + SLEEP_MS - 1), "neutral");
    assert_eq!(name(&f, 40_000 + SLEEP_MS), "sleepy");
}
#[test] fn only_idle_sleeps() {
    let mut f = Face::new(0);
    f.on_phase(phase(1), 0);
    assert_eq!(name(&f, SLEEP_MS * 3), "neutral", "listening never falls asleep");
    f.on_phase(phase(2), 0);
    assert_eq!(name(&f, SLEEP_MS * 3), "thinking");
}
#[test] fn a_cloud_emotion_beats_sleepy() {
    let mut f = Face::new(0);
    f.on_emotion("surprised", SLEEP_MS + 5);
    assert_eq!(name(&f, SLEEP_MS + 5), "surprised");
    assert_eq!(name(&f, SLEEP_MS + 5 + HOLD_MS), "sleepy", "and after the hold it is asleep again");
}
#[test] fn a_clock_that_runs_backwards_does_not_panic_or_sleep() {
    let f = Face::new(100_000);
    assert_eq!(name(&f, 5), "neutral");
}
#[test] fn the_timers_are_the_documented_lengths() {
    assert_eq!(HOLD_MS, 8_000);
    assert_eq!(SLEEP_MS, 60_000);
}
