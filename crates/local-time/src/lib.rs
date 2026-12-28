#![no_std]

mod zones;

use core::fmt::Write as _;

pub use zones::TZDATA_VERSION;

pub const RULE_MAX: usize = 48;
pub const ZONE_MAX: usize = 64;
pub const DEFAULT_RULE: &str = "PST8PDT,M3.2.0,M11.1.0";

pub type Rule = heapless::String<RULE_MAX>;

const RECORD_MAGIC: [u8; 6] = *b"SWTZ01";
const RECORD_RULE_AT: usize = RECORD_MAGIC.len() + 1;
const RECORD_SUM_AT: usize = RECORD_RULE_AT + RULE_MAX;
pub const RECORD_LEN: usize = RECORD_SUM_AT + 2;

pub fn encode_record(rule: &Rule) -> [u8; RECORD_LEN] {
    let mut buf = [0u8; RECORD_LEN];
    buf[..RECORD_MAGIC.len()].copy_from_slice(&RECORD_MAGIC);
    buf[RECORD_MAGIC.len()] = rule.len() as u8;
    buf[RECORD_RULE_AT..RECORD_RULE_AT + rule.len()].copy_from_slice(rule.as_bytes());
    let sum = record_sum(&buf[..RECORD_SUM_AT]);
    buf[RECORD_SUM_AT..].copy_from_slice(&sum.to_le_bytes());
    buf
}

pub fn decode_record(buf: &[u8; RECORD_LEN]) -> Option<Rule> {
    let (body, sum) = buf.split_at(RECORD_SUM_AT);
    if !body.starts_with(&RECORD_MAGIC) || sum != record_sum(body).to_le_bytes() {
        return None;
    }
    let len = usize::from(body[RECORD_MAGIC.len()]);
    let rule = core::str::from_utf8(body[RECORD_RULE_AT..].get(..len)?).ok()?;
    Tz::parse(rule)?;
    Rule::try_from(rule).ok()
}

fn record_sum(body: &[u8]) -> u16 {
    body.iter().fold(0, |sum: u16, &b| sum.wrapping_add(u16::from(b)))
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Civil {
    pub year: i32,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
    pub weekday: u8,
}

pub fn unix_from_civil(year: i32, month: u8, day: u8, hour: u8, minute: u8, second: u8) -> i64 {
    days_from_civil(year, month, day) * 86_400
        + i64::from(hour) * 3600
        + i64::from(minute) * 60
        + i64::from(second)
}

pub fn civil_from_unix(unix: i64) -> Civil {
    let days = unix.div_euclid(86_400);
    let secs = unix.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    Civil {
        year,
        month,
        day,
        hour: (secs / 3600) as u8,
        minute: (secs % 3600 / 60) as u8,
        second: (secs % 60) as u8,
        weekday: (days + 4).rem_euclid(7) as u8,
    }
}

pub fn rebase_second_of_day(mark: u32, before: u32, after: u32) -> u32 {
    let elapsed = (before + 86_400 - mark) % 86_400;
    (after + 86_400 - elapsed) % 86_400
}

fn days_from_civil(year: i32, month: u8, day: u8) -> i64 {
    let m = i64::from(month);
    let y = i64::from(year) - i64::from(m <= 2);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * ((m + 9) % 12) + 2) / 5 + i64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(days: i64) -> (i32, u8, u8) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    ((yoe + era * 400 + i64::from(month <= 2)) as i32, month as u8, day as u8)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Transition {
    month: u8,
    week: u8,
    weekday: u8,
    at: i32,
}

impl Transition {
    fn utc(self, year: i32, offset: i32) -> i64 {
        let first = days_from_civil(year, self.month, 1);
        let next = if self.month == 12 {
            days_from_civil(year + 1, 1, 1)
        } else {
            days_from_civil(year, self.month + 1, 1)
        };
        let lead = (i64::from(self.weekday) - (first + 4)).rem_euclid(7);
        let mut day = first + lead + 7 * (i64::from(self.week) - 1);
        while day >= next {
            day -= 7;
        }
        day * 86_400 + i64::from(self.at) - i64::from(offset)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Dst {
    offset: i32,
    start: Transition,
    end: Transition,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Tz {
    std: i32,
    dst: Option<Dst>,
}

impl Tz {
    pub fn parse(rule: &str) -> Option<Tz> {
        let mut c = Cursor { s: rule.as_bytes(), i: 0 };
        c.name()?;
        let std = -c.hms(24)?;
        if c.done() {
            return Some(Tz { std, dst: None });
        }
        c.name()?;
        let offset = if c.peek().is_some_and(|b| b != b',') { -c.hms(24)? } else { std + 3600 };
        c.eat(b',').then_some(())?;
        let start = c.transition()?;
        c.eat(b',').then_some(())?;
        let end = c.transition()?;
        c.done().then_some(Tz { std, dst: Some(Dst { offset, start, end }) })
    }

    pub fn offset_at(&self, unix: i64) -> i32 {
        let Some(dst) = self.dst else { return self.std };
        let year = civil_from_unix(unix.saturating_add(i64::from(self.std))).year;
        let start = dst.start.utc(year, self.std);
        let end = dst.end.utc(year, dst.offset);
        let in_dst = if start < end {
            (start..end).contains(&unix)
        } else {
            !(end..start).contains(&unix)
        };
        if in_dst { dst.offset } else { self.std }
    }

    pub fn local(&self, unix: i64) -> Civil {
        civil_from_unix(unix.saturating_add(i64::from(self.offset_at(unix))))
    }
}

impl Default for Tz {
    fn default() -> Self {
        Tz::parse(DEFAULT_RULE).unwrap_or(Tz { std: 0, dst: None })
    }
}

struct Cursor<'a> {
    s: &'a [u8],
    i: usize,
}

impl Cursor<'_> {
    fn peek(&self) -> Option<u8> {
        self.s.get(self.i).copied()
    }

    fn done(&self) -> bool {
        self.i >= self.s.len()
    }

    fn eat(&mut self, b: u8) -> bool {
        let hit = self.peek() == Some(b);
        self.i += usize::from(hit);
        hit
    }

    fn take_while(&mut self, ok: impl Fn(u8) -> bool) -> usize {
        let start = self.i;
        while self.peek().is_some_and(&ok) {
            self.i += 1;
        }
        self.i - start
    }

    fn name(&mut self) -> Option<()> {
        let len = if self.eat(b'<') {
            let len = self.take_while(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'-');
            self.eat(b'>').then_some(len)?
        } else {
            self.take_while(|b| b.is_ascii_alphabetic())
        };
        (len >= 3).then_some(())
    }

    fn number(&mut self, max: i32) -> Option<i32> {
        let start = self.i;
        let digits = self.take_while(|b| b.is_ascii_digit());
        if digits == 0 || digits > 6 {
            return None;
        }
        let n = self.s[start..self.i]
            .iter()
            .fold(0, |n, &d| n * 10 + i32::from(d - b'0'));
        (n <= max).then_some(n)
    }

    fn hms(&mut self, max_hours: i32) -> Option<i32> {
        let sign = if self.eat(b'-') {
            -1
        } else {
            self.eat(b'+');
            1
        };
        let mut secs = self.number(max_hours)? * 3600;
        if self.eat(b':') {
            secs += self.number(59)? * 60;
            if self.eat(b':') {
                secs += self.number(59)?;
            }
        }
        Some(sign * secs)
    }

    fn transition(&mut self) -> Option<Transition> {
        self.eat(b'M').then_some(())?;
        let month = self.number(12)?;
        self.eat(b'.').then_some(())?;
        let week = self.number(5)?;
        self.eat(b'.').then_some(())?;
        let weekday = self.number(6)?;
        let at = if self.eat(b'/') { self.hms(167)? } else { 7200 };
        (month >= 1 && week >= 1).then_some(Transition {
            month: month as u8,
            week: week as u8,
            weekday: weekday as u8,
            at,
        })
    }
}

pub fn rule_for_zone(zone: &str) -> Option<&'static str> {
    zones::ZONES
        .lines()
        .find_map(|line| line.split_once(' ').filter(|(name, _)| *name == zone))
        .map(|(_, rule)| rule)
}

fn fixed_rule(offset: i32) -> Option<Rule> {
    let a = offset.unsigned_abs();
    if a > 24 * 3600 {
        return None;
    }
    let (h, m, s) = (a / 3600, a % 3600 / 60, a % 60);
    let (name_sign, posix_sign) = if offset < 0 { ('-', "") } else { ('+', "-") };
    let mut rule = Rule::new();
    write!(rule, "<{name_sign}{h:02}{m:02}>{posix_sign}{h}:{m:02}:{s:02}").ok()?;
    Some(rule)
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Located {
    pub zone: heapless::String<ZONE_MAX>,
    pub rule: Rule,
}

pub fn locate(response: &[u8], now: i64) -> Option<Located> {
    find(response, br#""status":"success""#)?;
    let zone = string_field(response, br#""timezone":""#).unwrap_or_default();
    let live = int_field(response, br#""offset":"#);
    let known = rule_for_zone(&zone).filter(|rule| {
        live.is_none_or(|live| Tz::parse(rule).is_some_and(|tz| tz.offset_at(now) == live))
    });
    let rule = match known {
        Some(rule) => Rule::try_from(rule).ok()?,
        None => fixed_rule(live?)?,
    };
    Some(Located { zone, rule })
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

fn string_field(hay: &[u8], key: &[u8]) -> Option<heapless::String<ZONE_MAX>> {
    let value = &hay[find(hay, key)? + key.len()..];
    let end = value.iter().position(|&b| b == b'"')?;
    let mut out = heapless::String::new();
    for &b in value[..end].iter().filter(|&&b| b != b'\\') {
        if !(b.is_ascii_alphanumeric() || b"/_+-".contains(&b)) {
            return None;
        }
        out.push(char::from(b)).ok()?;
    }
    Some(out)
}

fn int_field(hay: &[u8], key: &[u8]) -> Option<i32> {
    let mut c = Cursor { s: &hay[find(hay, key)? + key.len()..], i: 0 };
    let sign = if c.eat(b'-') { -1 } else { 1 };
    Some(sign * c.number(999_999)?)
}
