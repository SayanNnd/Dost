//! A very small web server: one request on each connection. Enough for the imitations.
use std::collections::HashMap;

use tokio::{
    io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
    net::TcpStream,
};

const LARGEST: usize = 100_000_000;

pub struct Request {
    pub method: String,
    /// Without the query.
    pub path: String,
    pub headers: HashMap<String, String>,
    pub body: Vec<u8>,
}

pub struct Response {
    pub status: u16,
    pub kind: &'static str,
    pub body: Vec<u8>,
}

/// What the start of a connection says, without taking it from the connection.
pub async fn is_websocket(stream: &TcpStream) -> bool {
    let mut start = [0; 2048];
    let Ok(length) = stream.peek(&mut start).await else { return false };
    String::from_utf8_lossy(&start[..length]).to_lowercase().contains("upgrade: websocket")
}

pub async fn read(stream: &mut BufReader<TcpStream>) -> Option<Request> {
    let mut line = String::new();
    stream.read_line(&mut line).await.ok()?;
    let mut words = line.split_whitespace();
    let (method, target) = (words.next()?.to_owned(), words.next()?.to_owned());
    let mut headers = HashMap::new();
    loop {
        line.clear();
        stream.read_line(&mut line).await.ok()?;
        let Some((name, value)) = line.trim_end().split_once(':') else { break };
        headers.insert(name.to_lowercase(), value.trim().to_owned());
    }
    let length = headers.get("content-length").and_then(|n| n.parse().ok()).unwrap_or(0);
    if length > LARGEST {
        return None;
    }
    let mut body = vec![0; length];
    stream.read_exact(&mut body).await.ok()?;
    Some(Request { method, path: target.split('?').next()?.to_owned(), headers, body })
}

pub async fn write(stream: &mut BufReader<TcpStream>, response: Response) {
    write_with(stream, response, "").await;
}

/// `more` has other lines for the head, each with its end.
pub async fn write_with(stream: &mut BufReader<TcpStream>, response: Response, more: &str) {
    // A page in the extension is another site for the browser, so allow it.
    let head = format!(
        "HTTP/1.1 {} X\r\ncontent-type: {}\r\ncontent-length: {}\r\nconnection: close\r\naccess-control-allow-origin: *\r\naccess-control-allow-headers: *\r\naccess-control-allow-methods: *\r\n{more}\r\n",
        response.status,
        response.kind,
        response.body.len()
    );
    let _ = stream.write_all(head.as_bytes()).await;
    let _ = stream.write_all(&response.body).await;
    let _ = stream.flush().await;
    let _ = stream.shutdown().await;
}
