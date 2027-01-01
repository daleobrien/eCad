//! A web server for the web build, on this computer only. Any plain one won't
//! do: a browser gives a page shared memory, which eCad's threads need, only
//! with the two headers sent here (`HEADERS`). A website has to send them too.
//!
//! On Cloudflare `web/_headers` sends them.

use std::fs;
use std::io::{BufRead, BufReader, Read, Result, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

/// Sent with every answer. `no-cache` has the browser ask each time whether a
/// file has changed.
const HEADERS: &str = "Cross-Origin-Opener-Policy: same-origin\r\n\
    Cross-Origin-Embedder-Policy: require-corp\r\n\
    Cache-Control: no-cache\r\n\
    Connection: close\r\n";
/// The longest request read, with its headers.
const LONGEST: u64 = 64 * 1024;

/// Serve `folder` at `port` until stopped.
pub(crate) fn serve(folder: &Path, port: u16) -> Result<()> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))?;
    println!(
        "Serving {} at http://localhost:{port} (Ctrl-C to stop)",
        folder.display()
    );
    accept(&listener, folder)
}

/// Answer each connection on a thread of its own: a browser opens several,
/// and may ask nothing on some.
fn accept(listener: &TcpListener, folder: &Path) -> Result<()> {
    loop {
        let (stream, _) = listener.accept()?;
        let folder = folder.to_path_buf();
        std::thread::spawn(move || {
            // The browser going away is no concern of ours.
            let _ = answer(stream, &folder);
        });
    }
}

fn answer(mut stream: TcpStream, folder: &Path) -> Result<()> {
    stream.set_read_timeout(Some(Duration::from_secs(30)))?;
    let mut lines = BufReader::new(stream.try_clone()?.take(LONGEST)).lines();
    let request = lines.next().transpose()?.unwrap_or_default();
    let mut has = None;
    for line in lines {
        let line = line?;
        if line.is_empty() {
            break;
        }
        if let Some((name, value)) = line.split_once(':') {
            if name.eq_ignore_ascii_case("if-none-match") {
                has = Some(value.trim().to_string());
            }
        }
    }
    let mut words = request.split_whitespace();
    let (method, target) = (words.next().unwrap_or(""), words.next().unwrap_or(""));
    if !matches!(method, "GET" | "HEAD") {
        return reply(&mut stream, "501 Not Implemented", "", b"", method);
    }
    let found = file(folder, target).and_then(|path| {
        let about = fs::metadata(&path).ok()?;
        let changed = about.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
        let tag = format!("\"{:x}-{:x}\"", changed.as_nanos(), about.len());
        Some((path, tag))
    });
    let Some((path, tag)) = found else {
        let kind = "Content-Type: text/plain\r\n";
        return reply(&mut stream, "404 Not Found", kind, b"Not found\n", method);
    };
    let about = format!("Content-Type: {}\r\nETag: {tag}\r\n", kind(&path));
    if has.as_deref() == Some(&tag) {
        return reply(&mut stream, "304 Not Modified", &about, b"", method);
    }
    let content = fs::read(&path)?;
    reply(&mut stream, "200 OK", &about, &content, method)
}

fn reply(
    stream: &mut TcpStream,
    status: &str,
    about: &str,
    content: &[u8],
    method: &str,
) -> Result<()> {
    let length = content.len();
    write!(
        stream,
        "HTTP/1.1 {status}\r\n{HEADERS}{about}Content-Length: {length}\r\n\r\n"
    )?;
    if method != "HEAD" {
        stream.write_all(content)?;
    }
    stream.flush()
}

/// The file in `folder` that `target` asks for; none outside it.
fn file(folder: &Path, target: &str) -> Option<PathBuf> {
    let path = unescaped(target.split(['?', '#']).next()?)?;
    let mut file = folder.to_path_buf();
    for part in path.strip_prefix('/')?.split('/') {
        if part == ".." || part.contains(['\\', ':', '\0']) {
            return None;
        }
        if !matches!(part, "" | ".") {
            file.push(part);
        }
    }
    if file.is_dir() {
        file.push("index.html");
    }
    file.is_file().then_some(file)
}

/// `text` with its `%20`s and the like undone.
fn unescaped(text: &str) -> Option<String> {
    let mut bytes = text.bytes();
    let mut out = Vec::new();
    while let Some(byte) = bytes.next() {
        if byte == b'%' {
            let digit = |byte: Option<u8>| char::from(byte?).to_digit(16);
            let (high, low) = (digit(bytes.next())?, digit(bytes.next())?);
            out.push(u8::try_from(high * 16 + low).ok()?);
        } else {
            out.push(byte);
        }
    }
    String::from_utf8(out).ok()
}

/// What a browser is told `path` is. It runs scripts and wasm only when told
/// that's what they are.
fn kind(path: &Path) -> &'static str {
    match path.extension().and_then(|kind| kind.to_str()) {
        Some("html") => "text/html",
        Some("js") => "text/javascript",
        Some("wasm") => "application/wasm",
        Some("css") => "text/css",
        Some("json") => "application/json",
        Some("svg") => "image/svg+xml",
        Some("png") => "image/png",
        _ => "application/octet-stream",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_are_sent_with_the_headers_threads_need_and_none_from_outside() {
        let dir = std::env::temp_dir().join(format!("ecad_serve_{}", std::process::id()));
        let folder = dir.join("web");
        fs::create_dir_all(&folder).unwrap();
        fs::write(dir.join("secret"), "outside").unwrap();
        fs::write(folder.join("index.html"), "the page").unwrap();
        fs::write(folder.join("a b.wasm"), "wasm").unwrap();
        let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let address = listener.local_addr().unwrap();
        let served = folder.clone();
        std::thread::spawn(move || accept(&listener, &served));
        let ask = |request: &str| {
            let mut stream = TcpStream::connect(address).unwrap();
            write!(stream, "{request}\r\n\r\n").unwrap();
            let mut answer = String::new();
            stream.read_to_string(&mut answer).unwrap();
            assert!(answer.contains("Cross-Origin-Opener-Policy: same-origin\r\n"));
            assert!(answer.contains("Cross-Origin-Embedder-Policy: require-corp\r\n"));
            answer
        };

        let page = ask("GET /?new HTTP/1.1");
        assert!(page.starts_with("HTTP/1.1 200 OK\r\n"), "{page}");
        assert!(page.ends_with("\r\n\r\nthe page"), "{page}");
        let wasm = ask("GET /a%20b.wasm HTTP/1.1");
        assert!(wasm.contains("Content-Type: application/wasm\r\n"));
        let head = ask("HEAD /a%20b.wasm HTTP/1.1");
        assert!(head.contains("Content-Length: 4\r\n") && head.ends_with("\r\n\r\n"));

        let tag = page.lines().find_map(|l| l.strip_prefix("ETag: ")).unwrap();
        let again = ask(&format!("GET / HTTP/1.1\r\nIf-None-Match: {tag}"));
        assert!(again.starts_with("HTTP/1.1 304"), "{again}");

        for outside in ["/../secret", "/%2e%2e/secret", "/none", "/%2"] {
            let answer = ask(&format!("GET {outside} HTTP/1.1"));
            assert!(answer.starts_with("HTTP/1.1 404"), "{answer}");
        }
        fs::remove_dir_all(dir).unwrap();
    }
}
