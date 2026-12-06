#![no_std]

use core::fmt::Write as _;

pub const PATH_MAX: usize = 128;

const FAHRENHEIT_COUNTRIES: [&str; 14] =
    ["US", "PR", "GU", "VI", "AS", "MP", "UM", "BS", "BZ", "KY", "LR", "PW", "FM", "MH"];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TempUnit {
    Celsius,
    Fahrenheit,
}

impl TempUnit {
    pub fn for_country(code: &str) -> Self {
        if FAHRENHEIT_COUNTRIES.contains(&code) {
            TempUnit::Fahrenheit
        } else {
            TempUnit::Celsius
        }
    }

    pub fn symbol(self) -> char {
        match self {
            TempUnit::Celsius => 'C',
            TempUnit::Fahrenheit => 'F',
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Coords {
    pub lat: i32,
    pub lon: i32,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Place {
    pub coords: Option<Coords>,
    pub unit: Option<TempUnit>,
}

pub fn place(response: &[u8]) -> Place {
    if find(response, br#""status":"success""#).is_none() {
        return Place::default();
    }
    let lat = number_after(response, br#""lat":"#, 2).filter(|v| v.abs() <= 9000);
    let lon = number_after(response, br#""lon":"#, 2).filter(|v| v.abs() <= 18000);
    Place {
        coords: lat.zip(lon).map(|(lat, lon)| Coords { lat, lon }),
        unit: country_code(response).map(TempUnit::for_country),
    }
}

pub fn forecast_path(at: Coords) -> heapless::String<PATH_MAX> {
    let mut path = heapless::String::new();
    let _ = write!(
        path,
        "/v1/forecast?latitude={}&longitude={}&current=temperature_2m,weather_code",
        Hundredths(at.lat),
        Hundredths(at.lon)
    );
    path
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Reading {
    pub tenths_c: i16,
    pub code: u8,
}

impl Reading {
    pub fn degrees(self, unit: TempUnit) -> i16 {
        let t = i32::from(self.tenths_c);
        let rounded = match unit {
            TempUnit::Celsius => (t + 5).div_euclid(10),
            TempUnit::Fahrenheit => (9 * t + 1600 + 25).div_euclid(50),
        };
        rounded as i16
    }
}

pub fn current(response: &[u8]) -> Option<Reading> {
    let tenths_c = number_after(response, br#""temperature_2m":"#, 1)?;
    let code = number_after(response, br#""weather_code":"#, 0)?;
    Some(Reading {
        tenths_c: i16::try_from(tenths_c).ok().filter(|t| t.abs() <= 1000)?,
        code: u8::try_from(code).ok()?,
    })
}

struct Hundredths(i32);

impl core::fmt::Display for Hundredths {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let sign = if self.0 < 0 { "-" } else { "" };
        let a = self.0.unsigned_abs();
        write!(f, "{sign}{}.{:02}", a / 100, a % 100)
    }
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

fn country_code(hay: &[u8]) -> Option<&str> {
    let key = br#""countryCode":""#;
    let start = find(hay, key)? + key.len();
    let code = hay.get(start..start + 2)?;
    (hay.get(start + 2) == Some(&b'"') && code.iter().all(u8::is_ascii_uppercase))
        .then(|| core::str::from_utf8(code).ok())
        .flatten()
}

fn number_after(hay: &[u8], key: &[u8], places: u32) -> Option<i32> {
    let mut start = 0;
    while let Some(pos) = find(&hay[start..], key) {
        let value = start + pos + key.len();
        if let Some(n) = fixed(&hay[value..], places) {
            return Some(n);
        }
        start = value;
    }
    None
}

fn fixed(s: &[u8], places: u32) -> Option<i32> {
    let neg = s.first() == Some(&b'-');
    let mut i = usize::from(neg);
    let mut whole: i32 = 0;
    let int_start = i;
    while let Some(d) = s.get(i).filter(|c| c.is_ascii_digit()) {
        whole = whole.checked_mul(10)?.checked_add(i32::from(d - b'0'))?;
        i += 1;
    }
    if i == int_start {
        return None;
    }
    let mut frac: i32 = 0;
    let mut round_up = false;
    if s.get(i) == Some(&b'.') {
        i += 1;
        let frac_start = i;
        while let Some(d) = s.get(i).filter(|c| c.is_ascii_digit()) {
            let taken = (i - frac_start) as u32;
            if taken < places {
                frac = frac * 10 + i32::from(d - b'0');
            } else if taken == places {
                round_up = *d >= b'5';
            }
            i += 1;
        }
        if i == frac_start {
            return None;
        }
        let taken = (i - frac_start) as u32;
        if taken < places {
            frac *= 10i32.pow(places - taken);
        }
    }
    if matches!(s.get(i), Some(b'e' | b'E')) {
        return None;
    }
    let magnitude = whole
        .checked_mul(10i32.checked_pow(places)?)?
        .checked_add(frac)?
        .checked_add(i32::from(round_up))?;
    Some(if neg { -magnitude } else { magnitude })
}
