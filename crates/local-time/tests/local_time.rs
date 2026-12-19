use local_time::{civil_from_unix, locate, rule_for_zone, unix_from_civil, Civil, Tz, DEFAULT_RULE};

type IpApiCase = (&'static [u8], Option<(&'static str, i32, i32)>);

const ORACLE: &str = include_str!("fixtures/oracle.tsv");

fn oracle_rows() -> impl Iterator<Item = (&'static str, &'static str, &'static str)> {
    ORACLE.lines().map(|line| {
        let mut cols = line.split('\t');
        (cols.next().unwrap(), cols.next().unwrap(), cols.next().unwrap())
    })
}

fn civil(year: i32, month: u8, day: u8, hour: u8, minute: u8, second: u8, weekday: u8) -> Civil {
    Civil { year, month, day, hour, minute, second, weekday }
}

fn tz(rule: &str) -> Tz {
    Tz::parse(rule).unwrap_or_else(|| panic!("{rule} did not parse"))
}

#[test]
fn every_tzdata_rule_matches_python_zoneinfo_across_transitions() {
    let mut checked = 0;
    for (zone, rule, probes) in oracle_rows() {
        assert_eq!(rule_for_zone(zone), Some(rule), "{zone}");
        let tz = tz(rule);
        for probe in probes.split(' ') {
            let (t, off) = probe.split_once(':').unwrap();
            let (t, off): (i64, i32) = (t.parse().unwrap(), off.parse().unwrap());
            assert_eq!(tz.offset_at(t), off, "{zone} ({rule}) at {t}");
            checked += 1;
        }
    }
    assert!(checked > 400, "oracle fixture looks truncated: {checked} probes");
}

#[test]
fn civil_time_round_trips_through_unix_time() {
    let cases = [
        (0, civil(1970, 1, 1, 0, 0, 0, 4)),
        (951_782_400, civil(2000, 2, 29, 0, 0, 0, 2)),
        (1_835_481_599, civil(2028, 2, 29, 23, 59, 59, 2)),
        (4_102_444_799, civil(2099, 12, 31, 23, 59, 59, 4)),
    ];
    for (unix, want) in cases {
        assert_eq!(civil_from_unix(unix), want, "{unix}");
    }
    for unix in (946_684_800..4_102_444_800).step_by(262_807) {
        let c = civil_from_unix(unix);
        assert_eq!(unix_from_civil(c.year, c.month, c.day, c.hour, c.minute, c.second), unix);
    }
}

#[test]
fn local_time_applies_the_zone_offset_across_a_date_boundary() {
    let cases = [
        (DEFAULT_RULE, unix_from_civil(2027, 1, 1, 5, 0, 0), civil(2026, 12, 31, 21, 0, 0, 4)),
        (DEFAULT_RULE, unix_from_civil(2027, 7, 1, 5, 0, 0), civil(2027, 6, 30, 22, 0, 0, 3)),
        (rule_for_zone("Asia/Kolkata").unwrap(), unix_from_civil(2027, 1, 1, 20, 0, 0), civil(2027, 1, 2, 1, 30, 0, 6)),
    ];
    for (rule, unix, want) in cases {
        assert_eq!(tz(rule).local(unix), want, "{rule} at {unix}");
    }
    assert_eq!(rule_for_zone("America/Los_Angeles"), Some(DEFAULT_RULE));
}

#[test]
fn malformed_rules_are_rejected() {
    let cases = [
        "",
        "PST",
        "PS8",
        "PST25",
        "PST8PDT",
        "PST8PDT,M3.2.0",
        "PST8PDT,M0.2.0,M11.1.0",
        "PST8PDT,M13.2.0,M11.1.0",
        "PST8PDT,M3.6.0,M11.1.0",
        "PST8PDT,M3.2.7,M11.1.0",
        "PST8PDT,M3.2.0/168,M11.1.0",
        "PST8PDT,M3.2.0,M11.1.0x",
        "PST8PDT,J60,J300",
        "<+05-5",
    ];
    for rule in cases {
        assert_eq!(Tz::parse(rule), None, "{rule:?}");
    }
}

#[test]
fn truncated_rules_never_panic() {
    for (_, rule, _) in oracle_rows() {
        for end in 0..rule.len() {
            let _ = Tz::parse(&rule[..end]);
        }
    }
}

#[test]
fn ip_api_answers_resolve_to_a_rule() {
    let now = unix_from_civil(2027, 1, 15, 12, 0, 0);
    let summer = unix_from_civil(2027, 7, 1, 12, 0, 0);
    let cases: [IpApiCase; 9] = [
        (
            b"HTTP/1.1 200 OK\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: 58\r\n\r\n{\"status\":\"success\",\"timezone\":\"Europe/London\",\"offset\":0}",
            Some(("Europe/London", 0, 3600)),
        ),
        (br#"{"status":"success","timezone":"America\/New_York","offset":-18000}"#, Some(("America/New_York", -18000, -14400))),
        (br#"{"status":"success","timezone":"Europe/London"}"#, Some(("Europe/London", 0, 3600))),
        (br#"{"status":"success","timezone":"America/Havana","offset":-14400}"#, Some(("America/Havana", -14400, -14400))),
        (br#"{"status":"success","timezone":"Mars/Olympus_Mons","offset":19800}"#, Some(("Mars/Olympus_Mons", 19800, 19800))),
        (br#"{"status":"success","offset":-34200}"#, Some(("", -34200, -34200))),
        (br#"{"status":"fail","message":"reserved range"}"#, None),
        (br#"{"status":"success","timezone":"Mars/Olympus_Mons"}"#, None),
        (br#"{"status":"success","timezone":"Mars/Olympus_Mons","offset":999999}"#, None),
    ];
    for (body, want) in cases {
        let got = locate(body, now).map(|l| {
            let tz = tz(&l.rule);
            (l.zone, tz.offset_at(now), tz.offset_at(summer))
        });
        assert_eq!(
            got.as_ref().map(|(zone, now, summer)| (zone.as_str(), *now, *summer)),
            want,
            "{}",
            String::from_utf8_lossy(body)
        );
    }
}
