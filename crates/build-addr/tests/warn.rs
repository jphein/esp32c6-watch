use build_addr::{LAN_VARS, unset_warnings};

const SIX: [&str; 6] = ["OTA_URL", "SCRY_HOST", "MQTT_BROKER", "STT_BRIDGE_IP", "STORY_DAEMON_HOST", "STORY_DAEMON_IP"];

fn run<'a>(get: impl Fn(&str) -> Option<&'a str>) -> (usize, String) {
    let mut s = String::new();
    let n = unset_warnings(get, &mut s).unwrap();
    (n, s)
}

#[test]
fn the_list_is_the_six_variables() {
    let mut have: Vec<&str> = LAN_VARS.to_vec();
    have.sort();
    let mut want = SIX.to_vec();
    want.sort();
    assert_eq!(have, want);
}

#[test]
fn every_unset_variable_gets_one_warning_line_naming_it() {
    let (n, out) = run(|_| None);
    assert_eq!(n, 6);
    for v in SIX {
        assert!(out.contains(&format!("cargo:warning={v} unset, using documentation address\n")), "no line for {v}: {out}");
    }
    assert_eq!(out.lines().count(), 6);
}

#[test]
fn set_variables_get_no_warning() {
    let (n, out) = run(|_| Some("192.0.2.9"));
    assert_eq!((n, out.as_str()), (0, ""));
}

#[test]
fn an_empty_value_counts_as_unset() {
    let (n, out) = run(|v| if v == "STORY_DAEMON_HOST" { Some("") } else { Some("x") });
    assert_eq!(n, 1);
    assert!(out.contains("STORY_DAEMON_HOST"));
}

#[test]
fn one_set_five_warn_and_a_value_is_never_echoed() {
    let (n, out) = run(|v| if v == "SCRY_HOST" { Some("SECRETVALUE") } else { None });
    assert_eq!(n, 5);
    assert!(!out.contains("SECRETVALUE") && !out.contains("SCRY_HOST"));
}

#[test]
fn nonempty_passes_a_value_through() {
    const H: &str = build_addr::nonempty("story-daemon.example");
    assert_eq!(H, "story-daemon.example");
}

#[test]
#[should_panic(expected = "empty value")]
fn nonempty_panics_on_an_empty_value() {
    let _ = build_addr::nonempty(std::hint::black_box(""));
}
