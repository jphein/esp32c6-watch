//! Host tests for `echo-safe` (#143): a payload the firmware echoes into the serial log must not carry a raw
//! control character, because the log is read line by line and a newline in the payload would start a second
//! log line whose content the sender chose.
use echo_safe::Escaped;

fn esc(s: &str) -> String {
    format!("{}", Escaped(s))
}

#[test]
fn newline_and_carriage_return_are_written_as_text() {
    assert_eq!(esc("a\nb"), "a\\nb");
    assert_eq!(esc("a\rb"), "a\\rb");
    assert_eq!(esc("a\r\nb"), "a\\r\\nb");
}

#[test]
fn tab_is_written_as_text() {
    assert_eq!(esc("a\tb"), "a\\tb");
}

#[test]
fn every_other_control_character_is_written_as_hex() {
    assert_eq!(esc("\u{0}"), "\\x00");
    assert_eq!(esc("\u{1b}[31m"), "\\x1b[31m", "an ANSI escape cannot reach the terminal");
    assert_eq!(esc("\u{b}\u{c}"), "\\x0b\\x0c");
    assert_eq!(esc("\u{1f}"), "\\x1f");
    assert_eq!(esc("\u{7f}"), "\\x7f", "DEL is a control character too");
}

#[test]
fn no_raw_control_character_survives_in_any_output() {
    for c in (0u32..=0x9f).chain([0x2028, 0x2029]) {
        let s = format!("x{}y", char::from_u32(c).unwrap());
        let out = esc(&s);
        assert!(out.chars().all(|ch| !ch.is_control()), "byte {c:#04x} left a control character in {out:?}");
    }
}

#[test]
fn a_payload_that_would_start_a_second_log_line_stays_on_one() {
    let out = esc("junk\nException 'Instruction access fault' mepc=0x2\npanicked at x");
    assert!(!out.contains('\n') && !out.contains('\r'));
    assert!(out.starts_with("junk\\nException"), "the text is still readable: {out}");
}

#[test]
fn printable_text_is_unchanged_including_space_and_unicode() {
    assert_eq!(esc("Hello, world! ~ {}[]|:;"), "Hello, world! ~ {}[]|:;");
    assert_eq!(esc(" "), " ", "space (0x20) is not a control character");
    assert_eq!(esc("~"), "~", "0x7e is the last printable ASCII");
    assert_eq!(esc("café ☃ 日本"), "café ☃ 日本");
    assert_eq!(esc(""), "");
}

#[test]
fn c1_controls_are_written_as_text() {
    // U+0080..=U+009F: U+0085 (NEL) is a line break to some readers, U+009B is a CSI to some terminals
    assert_eq!(esc("a\u{85}b"), "a\\u{85}b");
    assert_eq!(esc("\u{9b}31m"), "\\u{9b}31m");
    assert_eq!(esc("\u{80}"), "\\u{80}");
    assert_eq!(esc("\u{9f}"), "\\u{9f}");
}

#[test]
fn the_unicode_line_and_paragraph_separators_are_written_as_text() {
    assert_eq!(esc("a\u{2028}b"), "a\\u{2028}b");
    assert_eq!(esc("a\u{2029}b"), "a\\u{2029}b");
}

#[test]
fn the_characters_next_to_the_c1_and_separator_ranges_are_unchanged() {
    assert_eq!(esc("\u{a0}"), "\u{a0}", "U+00A0 no-break space");
    assert_eq!(esc("\u{2027}\u{202a}"), "\u{2027}\u{202a}");
    assert_eq!(esc("\u{7e}"), "~");
}

#[test]
fn a_backslash_is_left_alone() {
    // the escape is for log-line safety, not a reversible encoding: a literal backslash is written as is
    assert_eq!(esc("a\\nb"), "a\\nb");
}

#[test]
fn escaping_works_through_width_free_display_composition() {
    assert_eq!(format!("[SAY] from {}: {}", Escaped("node7"), Escaped("hi\nthere")), "[SAY] from node7: hi\\nthere");
}
