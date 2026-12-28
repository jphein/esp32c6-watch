use embassy_net::{dns::DnsQueryType, tcp::TcpSocket, Stack};
use embassy_time::{with_timeout, Duration};
use esp_println::println;
use local_time::Located;
use weather_model::Place;

pub const ENABLED: bool = match option_env!("GEO_LOOKUP") {
    Some(v) => matches!(v.as_bytes(), b"1"),
    None => false,
};

const HOST: &str = "ip-api.com";
const REQUEST: &[u8] =
    b"GET /json/?fields=status,countryCode,lat,lon,timezone,offset HTTP/1.0\r\nHost: ip-api.com\r\nConnection: close\r\n\r\n";

pub struct Lookup {
    pub tz: Option<Located>,
    pub place: Place,
}

pub async fn fetch(stack: Stack<'static>, now: u32) -> Option<Lookup> {
    match with_timeout(Duration::from_secs(8), fetch_inner(stack, now)).await {
        Ok(Ok(found)) => {
            match &found.tz {
                Some(tz) => println!("[TZ] {} -> {}", tz.zone, tz.rule),
                None => println!("[TZ] failed: no usable time zone in response"),
            }
            println!("[GEO] {:?}", found.place);
            Some(found)
        }
        Ok(Err(reason)) => {
            println!("[TZ] failed: {reason}");
            None
        }
        Err(_) => {
            println!("[TZ] failed: timeout (8s)");
            None
        }
    }
}

async fn fetch_inner(stack: Stack<'static>, now: u32) -> Result<Lookup, &'static str> {
    let addr = stack
        .dns_query(HOST, DnsQueryType::A)
        .await
        .ok()
        .and_then(|addrs| addrs.first().copied())
        .ok_or("dns")?;

    let mut rx_buf = [0u8; 1536];
    let mut tx_buf = [0u8; 128];
    let mut socket = TcpSocket::new(stack, &mut rx_buf, &mut tx_buf);
    socket.set_timeout(Some(Duration::from_secs(7)));
    socket.connect((addr, 80)).await.map_err(|_| "tcp connect")?;
    super::http::write_all(&mut socket, REQUEST).await?;

    let mut resp = [0u8; 512];
    let filled = super::http::read_to_end(&mut socket, &mut resp).await?;
    let resp = &resp[..filled];
    if !resp.starts_with(b"HTTP/1.0 200") && !resp.starts_with(b"HTTP/1.1 200") {
        return Err("http status not 200");
    }
    Ok(Lookup { tz: local_time::locate(resp, i64::from(now)), place: weather_model::place(resp) })
}
