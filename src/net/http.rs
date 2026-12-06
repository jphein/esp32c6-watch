use embassy_net::tcp::TcpSocket;

pub async fn write_all(socket: &mut TcpSocket<'_>, mut buf: &[u8]) -> Result<(), &'static str> {
    while !buf.is_empty() {
        match socket.write(buf).await {
            Ok(0) => return Err("tcp write: connection closed"),
            Ok(n) => buf = &buf[n..],
            Err(_) => return Err("tcp write"),
        }
    }
    Ok(())
}

pub async fn read_to_end(socket: &mut TcpSocket<'_>, buf: &mut [u8]) -> Result<usize, &'static str> {
    let mut filled = 0;
    loop {
        match socket.read(&mut buf[filled..]).await {
            Ok(0) => break,
            Ok(n) => {
                filled += n;
                if filled == buf.len() {
                    break;
                }
            }
            Err(_) => {
                if filled == 0 {
                    return Err("tcp read");
                }
                break; // parse whatever we already have
            }
        }
    }
    Ok(filled)
}
