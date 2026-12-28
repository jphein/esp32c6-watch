//! One-shot Open-Meteo weather fetch over plain HTTP/1.0.
//!
//! No TLS on the watch, so this talks to api.open-meteo.com on port 80.
//! The host is resolved with embassy-net's DNS socket (DHCP supplies the
//! resolver); if the lookup fails we fall back to a resolved IP baked in at
//! build review time, still sending the proper Host header (Open-Meteo is
//! name-routed behind a shared frontend).
//!
//! Called once per WiFi window, right after the NTP/MQTT burst and before
//! the firmware drops the association. Fire-and-forget like mqtt_ha: any
//! failure logs `[WX] failed: ...` and returns None — boot never blocks for
//! more than 8s and never breaks on a bad fetch.
//!
//! JSON parsing (crates/weather-model) is deliberately minimal: find the
//! `"temperature_2m":` and `"weather_code":` keys whose value is numeric (the
//! `current_units` object repeats the same keys with string values) and parse
//! the digits. No serde, no allocation.

use embassy_net::{dns::DnsQueryType, tcp::TcpSocket, IpAddress, Ipv4Address, Stack};
use embassy_time::{with_timeout, Duration};
use esp_println::println;
use weather_model::{Coords, Reading, TempUnit};

pub const DEFAULT_COORDS: Coords = Coords { lat: 4760, lon: -12230 };

const HOST: &str = "api.open-meteo.com";

/// Fallback if DNS is unavailable (api.open-meteo.com as of 2026-07).
const FALLBACK_IP: Ipv4Address = Ipv4Address::new(188, 40, 99, 226);

/// Fetch current weather. Never fails the caller: logs `[WX] ...` and
/// returns `None` on any error. Bounded at 8s wall time.
pub async fn fetch(stack: Stack<'static>, at: Coords) -> Option<Reading> {
    match with_timeout(Duration::from_secs(8), fetch_inner(stack, at)).await {
        Ok(Ok(wx)) => {
            println!("[WX] {}C, WMO code {}", wx.degrees(TempUnit::Celsius), wx.code);
            Some(wx)
        }
        Ok(Err(reason)) => {
            println!("[WX] failed: {reason}");
            None
        }
        Err(_) => {
            println!("[WX] failed: timeout (8s)");
            None
        }
    }
}

async fn fetch_inner(stack: Stack<'static>, at: Coords) -> Result<Reading, &'static str> {
    // Resolve, with a hardcoded fallback so a broken resolver doesn't kill
    // the feature outright.
    let addr = match stack.dns_query(HOST, DnsQueryType::A).await {
        Ok(addrs) => addrs.first().copied().unwrap_or(IpAddress::from(FALLBACK_IP)),
        Err(_) => {
            println!("[WX] dns failed, using fallback IP");
            IpAddress::from(FALLBACK_IP)
        }
    };

    let mut rx_buf = [0u8; 1024];
    let mut tx_buf = [0u8; 512];
    let mut socket = TcpSocket::new(stack, &mut rx_buf, &mut tx_buf);
    socket.set_timeout(Some(Duration::from_secs(7)));

    socket.connect((addr, 80)).await.map_err(|_| "tcp connect")?;

    // HTTP/1.0 implies Connection: close, so "read until EOF" frames the
    // response for us — no chunked encoding, no keep-alive.
    let path = weather_model::forecast_path(at);
    let mut req: heapless::Vec<u8, 256> = heapless::Vec::new();
    req.extend_from_slice(b"GET ").map_err(|_| "req too large")?;
    req.extend_from_slice(path.as_bytes()).map_err(|_| "req too large")?;
    req.extend_from_slice(b" HTTP/1.0\r\nHost: ").map_err(|_| "req too large")?;
    req.extend_from_slice(HOST.as_bytes()).map_err(|_| "req too large")?;
    req.extend_from_slice(b"\r\n\r\n").map_err(|_| "req too large")?;
    super::http::write_all(&mut socket, &req).await?;

    // Headers + JSON body comfortably fit in 1.5KB; anything past that is
    // ignored (both keys appear early in the body).
    let mut resp = [0u8; 1536];
    let filled = super::http::read_to_end(&mut socket, &mut resp).await?;
    let resp = &resp[..filled];

    if !resp.starts_with(b"HTTP/1.0 200") && !resp.starts_with(b"HTTP/1.1 200") {
        return Err("http status not 200");
    }

    weather_model::current(resp).ok_or("no temperature_2m or weather_code")
}
