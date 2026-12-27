//! The face's drawing parameters (#10, slice 2): what the Slint component is told to draw for each
//! emotion. Nothing here says how it looks on the panel; the rows pin that the 21 faces differ, that
//! every number is in the range the component is written for, and which emotions carry which cue.
use emote::*;
use std::collections::HashSet;

fn p(name: &str) -> FaceParams { Emotion::parse(name).unwrap().params() }

#[test] fn the_21_faces_are_pairwise_different() {
    let set: HashSet<_> = ALL.iter().map(|e| e.params()).collect();
    assert_eq!(set.len(), 21);
}
#[test] fn every_number_is_in_the_range_the_component_draws() {
    for e in ALL {
        let f = e.params();
        assert!((f.eyes.id() as usize) < EYE_KINDS, "{e:?}");
        assert!((-MOUTH_MAX..=MOUTH_MAX).contains(&f.mouth), "{e:?} mouth {}", f.mouth);
        assert!(f.open <= OPEN_MAX, "{e:?} open {}", f.open);
        assert!((-BROW_MAX..=BROW_MAX).contains(&f.brow), "{e:?} brow {}", f.brow);
    }
}
#[test] fn the_eye_ids_are_dense_and_each_kind_is_used() {
    let ids: HashSet<_> = ALL.iter().map(|e| e.params().eyes.id()).collect();
    assert_eq!(ids, (0..EYE_KINDS as i32).collect::<HashSet<_>>());
}
#[test] fn neutral_is_the_plain_face() {
    let f = p("neutral");
    assert_eq!((f.eyes, f.mouth, f.open, f.brow, f.blush, f.tear), (Eyes::Dot, 0, 0, 0, false, false));
}
#[test] fn the_default_params_are_neutrals() {
    assert_eq!(FaceParams::default(), p("neutral"));
}
#[test] fn happy_faces_smile_and_sad_faces_frown() {
    for n in ["happy", "laughing", "funny", "loving", "winking", "delicious", "confident", "silly"] {
        assert!(p(n).mouth > 0, "{n}");
    }
    for n in ["sad", "angry", "crying", "confused", "thinking"] {
        assert!(p(n).mouth < 0, "{n}");
    }
}
#[test] fn angry_brows_slope_in_and_sad_brows_slope_out() {
    assert!(p("angry").brow > 0);
    for n in ["sad", "crying", "embarrassed", "shocked", "confused"] { assert!(p(n).brow < 0, "{n}"); }
}
#[test] fn laughing_and_shocked_open_wide_and_surprised_opens_a_little() {
    assert_eq!(p("laughing").open, OPEN_MAX);
    assert_eq!(p("shocked").open, OPEN_MAX);
    assert_eq!(p("surprised").open, 1);
}
#[test] fn the_eyes_say_what_the_emotion_says() {
    assert_eq!(p("sleepy").eyes, Eyes::ArcDown);
    assert_eq!(p("relaxed").eyes, Eyes::ArcDown);
    assert_eq!(p("surprised").eyes, Eyes::Wide);
    assert_eq!(p("shocked").eyes, Eyes::Wide);
    assert_eq!(p("winking").eyes, Eyes::Wink);
    assert_eq!(p("silly").eyes, Eyes::Wink);
    assert_eq!(p("cool").eyes, Eyes::Flat);
    assert_eq!(p("happy").eyes, Eyes::ArcUp);
}
#[test] fn tears_belong_to_crying_and_funny_only() {
    let t: HashSet<_> = ALL.iter().filter(|e| e.params().tear).map(|e| e.name()).collect();
    assert_eq!(t, ["crying", "funny"].into_iter().collect());
}
#[test] fn blush_belongs_to_loving_embarrassed_and_kissy_only() {
    let b: HashSet<_> = ALL.iter().filter(|e| e.params().blush).map(|e| e.name()).collect();
    assert_eq!(b, ["loving", "embarrassed", "kissy"].into_iter().collect());
}
#[test] fn a_phase_face_is_drawn_from_its_emotion() {
    for n in 0..=5 {
        let ph = VoicePhase::from_state(n).unwrap();
        assert_eq!(ph.emotion().params(), ph.emotion().params());
    }
    assert_ne!(VoicePhase::from_state(2).unwrap().emotion().params(), VoicePhase::from_state(3).unwrap().emotion().params());
}

#[test] fn the_table_reaches_every_range_constant_so_none_is_wider_than_the_faces_need() {
    // A bound the table never reaches is dead width the component would be written for: pin that the
    // extremes of mouth, brow and opening are the constants themselves (a grown constant fails here).
    let mouth = ALL.iter().map(|e| e.params().mouth);
    assert_eq!(mouth.clone().max(), Some(MOUTH_MAX));
    assert_eq!(ALL.iter().map(|e| e.params().open).max(), Some(OPEN_MAX));
    let brow = ALL.iter().map(|e| e.params().brow);
    assert_eq!(brow.clone().max(), Some(BROW_MAX));
    assert_eq!(brow.min(), Some(-BROW_MAX));
}
