use build_addr::{ipv4, try_ipv4};

const FALLBACK: [u8; 4] = ipv4("192.0.2.11"); // the const path the firmware uses

#[test]
fn parses_good_addresses() {
    assert_eq!(FALLBACK, [192, 0, 2, 11]);
    assert_eq!(try_ipv4("0.0.0.0"), Some([0, 0, 0, 0]));
    assert_eq!(try_ipv4("255.255.255.255"), Some([255; 4]));
    assert_eq!(try_ipv4("198.51.100.7"), Some([198, 51, 100, 7]));
}

#[test]
fn rejects_malformed_addresses() {
    for bad in [
        "", "1.2.3", "1.2.3.4.5", "1.2.3.", ".1.2.3", "1..2.3", "256.1.1.1", "1.2.3.256", "1000.1.1.1",
        "1.2.3.4:80", " 1.2.3.4", "1.2.3.4 ", "a.b.c.d", "-1.2.3.4", "+1.2.3.4", "1.2.3.4\n", "0x7f.0.0.1",
        "192.0.2", "192,0,2,1", "0001.2.3.4", "1.2.3.0004",
    ] {
        assert_eq!(try_ipv4(bad), None, "accepted {bad:?}");
    }
}

#[test]
#[should_panic(expected = "bad IPv4")]
fn the_const_form_panics_on_a_malformed_value() {
    // same function a const context evaluates; at run time the panic is the same one.
    let _ = ipv4(std::hint::black_box("192.0.2"));
}
