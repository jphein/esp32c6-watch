use weather_model::{current, forecast_path, place, Coords, Place, Reading, TempUnit};

const IP_API: &[u8] = include_bytes!("fixtures/ip-api.http");
const OPEN_METEO: &[u8] = include_bytes!("fixtures/open-meteo.http");

const fn at(lat: i32, lon: i32) -> Option<Coords> {
    Some(Coords { lat, lon })
}

#[test]
fn place_reads_coordinates_and_country_independently() {
    let cases: [(&[u8], Place); 7] = [
        (IP_API, Place { coords: at(3903, -7750), unit: Some(TempUnit::Fahrenheit) }),
        (
            br#"{"status":"success","countryCode":"GB","lat":51.5074,"lon":-0.1278,"timezone":"Europe/London","offset":0}"#,
            Place { coords: at(5151, -13), unit: Some(TempUnit::Celsius) },
        ),
        (br#"{"status":"success","countryCode":"NZ","lat":-41,"lon":174.776}"#, Place { coords: at(-4100, 17478), unit: Some(TempUnit::Celsius) }),
        (br#"{"status":"success","countryCode":"US","lat":91.0,"lon":-77.5}"#, Place { coords: None, unit: Some(TempUnit::Fahrenheit) }),
        (br#"{"status":"success","countryCode":"g","lat":10.0,"lon":1e2}"#, Place { coords: None, unit: None }),
        (br#"{"status":"success","countryCode":"GBR","lat":10.0}"#, Place { coords: None, unit: None }),
        (br#"{"status":"fail","message":"private range","countryCode":"US","lat":1,"lon":1}"#, Place::default()),
    ];
    for (response, want) in cases {
        assert_eq!(place(response), want, "{}", String::from_utf8_lossy(response));
    }
}

#[test]
fn only_fahrenheit_countries_get_fahrenheit() {
    let fahrenheit = ["US", "PR", "GU", "BS", "BZ", "KY", "LR", "PW", "FM", "MH"];
    let celsius = ["GB", "CA", "MX", "IE", "AU", "DE", "IN", "JP"];
    for code in fahrenheit {
        assert_eq!(TempUnit::for_country(code), TempUnit::Fahrenheit, "{code}");
    }
    for code in celsius {
        assert_eq!(TempUnit::for_country(code), TempUnit::Celsius, "{code}");
    }
}

#[test]
fn forecast_path_keeps_the_sign_of_small_coordinates() {
    let cases = [
        (Coords { lat: 4760, lon: -12230 }, "latitude=47.60&longitude=-122.30"),
        (Coords { lat: -5, lon: -13 }, "latitude=-0.05&longitude=-0.13"),
        (Coords { lat: 0, lon: 17478 }, "latitude=0.00&longitude=174.78"),
    ];
    for (coords, want) in cases {
        let path = forecast_path(coords);
        assert!(path.starts_with("/v1/forecast?"), "{path}");
        assert!(path.contains(want), "{path} lacks {want}");
        assert!(path.ends_with("&current=temperature_2m,weather_code"), "{path}");
        assert!(!path.contains("temperature_unit"), "{path}");
    }
}

#[test]
fn current_reads_celsius_tenths_past_the_unit_strings() {
    let cases: [(&[u8], Option<Reading>); 5] = [
        (OPEN_METEO, Some(Reading { tenths_c: 80, code: 3 })),
        (
            br#"{"current_units":{"temperature_2m":"C","weather_code":"wmo code"},"current":{"temperature_2m":-0.45,"weather_code":71}}"#,
            Some(Reading { tenths_c: -5, code: 71 }),
        ),
        (br#"{"current":{"temperature_2m":12,"weather_code":0}}"#, Some(Reading { tenths_c: 120, code: 0 })),
        (br#"{"current":{"temperature_2m":8.0}}"#, None),
        (br#"{"current":{"temperature_2m":999.0,"weather_code":3}}"#, None),
    ];
    for (response, want) in cases {
        assert_eq!(current(response), want, "{}", String::from_utf8_lossy(response));
    }
}

#[test]
fn degrees_round_half_up_in_both_units() {
    let cases = [
        (80, 8, 46),
        (0, 0, 32),
        (-4, 0, 31),
        (-5, 0, 31),
        (-6, -1, 31),
        (-178, -18, 0),
        (25, 3, 37),
        (-225, -22, -8),
        (1000, 100, 212),
    ];
    for (tenths_c, c, f) in cases {
        let reading = Reading { tenths_c, code: 0 };
        assert_eq!(reading.degrees(TempUnit::Celsius), c, "{tenths_c} tenths °C");
        assert_eq!(reading.degrees(TempUnit::Fahrenheit), f, "{tenths_c} tenths °C in °F");
    }
}
