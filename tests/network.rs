//! Reproduce por HTTP desde un servidor local.

mod common;

use common::{player, samples, wait};
use ferroplay::store::Settings;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};

/// Sirve un solo archivo, con las peticiones parciales que necesita el salto de posición.
fn serve(data: Vec<u8>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let data: &'static [u8] = data.leak();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            std::thread::spawn(move || answer(stream, data));
        }
    });
    format!("http://{address}")
}

fn answer(mut stream: TcpStream, data: &[u8]) -> Option<()> {
    let mut lines = BufReader::new(stream.try_clone().ok()?).lines();
    let request = lines.next()?.ok()?;
    let mut start = 0;
    for line in lines.map_while(Result::ok).take_while(|l| !l.is_empty()) {
        if let Some(range) = line.to_lowercase().strip_prefix("range: bytes=") {
            start = range.split('-').next()?.parse().ok()?;
        }
    }
    if !request.contains("/video.mp4") {
        return stream
            .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .ok();
    }
    let body = data.get(start..)?;
    let head = format!(
        "HTTP/1.1 206 Partial Content\r\nContent-Type: video/mp4\r\nAccept-Ranges: bytes\r\n\
         Content-Range: bytes {start}-{}/{}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        data.len() - 1,
        data.len(),
        body.len()
    );
    stream.write_all(head.as_bytes()).ok()?;
    stream.write_all(body).ok()
}

#[test]
fn plays_seeks_and_remembers_network_addresses() {
    let Some(dir) = samples() else { return };
    let base = serve(std::fs::read(dir.join("largo.mp4")).unwrap());
    let url = format!("{base}/video.mp4");
    let mut p = player(Settings::default());
    p.open(std::slice::from_ref(&url), false);
    wait(&mut p, "reproducción", |p| p.state.time > 0.2);
    assert!(p.state.has_video() && p.state.duration > 89.0);
    p.seek_to(60.0, true);
    wait(&mut p, "salto", |p| p.state.time >= 60.0);
    p.save();
    let saved = p.store.settings.entry(&url).unwrap().position;
    assert!(saved >= 60.0, "guardó {saved}");

    p.open(&[format!("{base}/no-existe.mp4")], false);
    wait(&mut p, "aviso de error", |p| p.error.is_some());
    assert!(p.store.settings.entry(&format!("{base}/no-existe.mp4")).is_none());
}
