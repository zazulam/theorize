//! `theorize mcp --proxy <url>`: MCP over stdio for agents that can't speak HTTP, relayed
//! to the app's MCP endpoint (token from `THEORIZE_MCP_TOKEN`).

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;

/// Relay JSON-RPC lines from stdin to `url`, replies to stdout, until stdin closes.
pub fn proxy_stdio(url: &str, token: &str) -> std::io::Result<()> {
    let rest = url
        .strip_prefix("http://")
        .ok_or_else(|| std::io::Error::other("the proxy only speaks http:// to 127.0.0.1"))?;
    let (host, path) = rest
        .split_once('/')
        .map(|(h, p)| (h, format!("/{p}")))
        .unwrap_or((rest, "/".into()));
    let mut session: Option<String> = None;
    let stdin = std::io::stdin();
    let mut out = std::io::stdout().lock();
    for line in stdin.lock().lines() {
        let line = line?;
        if line.trim().is_empty() {
            continue;
        }
        let mut s = TcpStream::connect(host)?;
        let mut head = format!(
            "POST {path} HTTP/1.1\r\nHost: {host}\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nAccept: application/json\r\nContent-Length: {}\r\nConnection: close\r\n",
            line.len()
        );
        if let Some(id) = &session {
            head.push_str(&format!("Mcp-Session-Id: {id}\r\n"));
        }
        head.push_str("\r\n");
        s.write_all(head.as_bytes())?;
        s.write_all(line.as_bytes())?;
        let mut r = BufReader::new(s);
        let mut status = String::new();
        r.read_line(&mut status)?;
        let mut len = 0usize;
        loop {
            let mut h = String::new();
            if r.read_line(&mut h)? == 0 {
                break;
            }
            let h = h.trim_end();
            if h.is_empty() {
                break;
            }
            if let Some((k, v)) = h.split_once(':') {
                match k.trim().to_ascii_lowercase().as_str() {
                    "content-length" => len = v.trim().parse().unwrap_or(0),
                    "mcp-session-id" => session = Some(v.trim().to_owned()),
                    _ => {}
                }
            }
        }
        let mut body = vec![0; len];
        r.read_exact(&mut body)?;
        if !body.is_empty() && status.contains(" 200 ") {
            out.write_all(&body)?;
            out.write_all(b"\n")?;
            out.flush()?;
        } else if !status.contains(" 202 ") {
            eprintln!(
                "theorize mcp proxy: {} {}",
                status.trim(),
                String::from_utf8_lossy(&body)
            );
        }
    }
    Ok(())
}
