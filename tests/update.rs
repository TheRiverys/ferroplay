//! Actualización desde un servidor local que imita a GitHub.

use ferroplay::update::{Source, Status, run};
use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

/// SHA-256 de `b"instalador"`.
const HASH: &str = "3cd492e850ae757a18f455783b25fe60f15354d84c1002fe987a15b18531c5c6";

struct Server {
    base: String,
    downloads: Arc<AtomicUsize>,
}

/// Publica `tag` con un instalador en `path` cuya huella declarada es `hash`.
fn publish(tag: &str, path: &str, hash: &str) -> Server {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let name = format!("FerroPlay-{}-instalador.exe", tag.trim_start_matches('v'));
    let latest = serde_json::json!({
        "tag_name": tag,
        "assets": [
            { "name": "notas.txt", "browser_download_url": "http://example.invalid/", "digest": null },
            { "name": name, "browser_download_url": format!("{base}{path}"), "digest": format!("sha256:{hash}") },
        ],
    });
    let downloads = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&downloads);
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let mut lines = BufReader::new(stream.try_clone().unwrap()).lines().map_while(Result::ok);
            let request = lines.next().unwrap_or_default();
            lines.take_while(|l| !l.is_empty()).for_each(drop);
            let body = if request.contains("/latest") {
                latest.to_string()
            } else {
                count.fetch_add(1, Relaxed);
                "instalador".into()
            };
            let length = body.len();
            let _ = write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n{body}"
            );
        }
    });
    Server { base, downloads }
}

/// Estados por los que pasa la actualización de 0.3.0, y la carpeta de descarga.
fn update(server: &Server, name: &str) -> (Vec<Status>, PathBuf) {
    let source =
        Source { latest: format!("{}/latest", server.base), downloads: format!("{}/bien/", server.base) };
    let dir = std::env::temp_dir().join(format!("ferroplay-{name}-{}", std::process::id()));
    let mut seen = Vec::new();
    run(&source, "0.3.0", &dir, |s| seen.push(s));
    (seen, dir)
}

fn files(dir: &PathBuf) -> usize {
    fs::read_dir(dir).map_or(0, Iterator::count)
}

#[test]
fn downloads_a_newer_version_only_once() {
    let server = publish("v0.10.0", "/bien/x.exe", HASH);
    let (seen, dir) = update(&server, "nueva");
    assert_eq!(seen[0], Status::Checking);
    assert!(seen.contains(&Status::Downloading("0.10.0".into(), 100)), "{seen:?}");
    let Some(Status::Ready(ready)) = seen.last() else { panic!("{seen:?}") };
    assert_eq!(ready.version, "0.10.0");
    assert_eq!(fs::read(&ready.installer).unwrap(), b"instalador");

    assert_eq!(update(&server, "nueva").0.last(), seen.last());
    assert_eq!(server.downloads.load(Relaxed), 1);

    // Un archivo estropeado se vuelve a descargar.
    fs::write(&ready.installer, "otra cosa").unwrap();
    assert_eq!(update(&server, "nueva").0.last(), seen.last());
    assert_eq!(fs::read(&ready.installer).unwrap(), b"instalador");
    assert_eq!(files(&dir), 1);

    // Ya actualizado, no hace falta guardar el instalador.
    let server = publish("v0.3.0", "/bien/x.exe", HASH);
    assert_eq!(update(&server, "nueva").0, [Status::Checking, Status::Current]);
    assert!(!dir.exists());
}

#[test]
fn never_goes_back_to_an_older_version() {
    let server = publish("v0.2.9", "/bien/x.exe", HASH);
    assert_eq!(update(&server, "vieja").0, [Status::Checking, Status::Current]);
    assert_eq!(server.downloads.load(Relaxed), 0);
}

#[test]
fn rejects_installers_that_do_not_match() {
    let server = publish("v0.4.0", "/bien/x.exe", &"0".repeat(64));
    let (seen, dir) = update(&server, "alterada");
    assert!(matches!(seen.last(), Some(Status::Failed(_))), "{seen:?}");
    assert_eq!(files(&dir), 0);

    let server = publish("v0.4.0", "/otro-sitio/x.exe", HASH);
    assert!(matches!(update(&server, "ajena").0.last(), Some(Status::Failed(_))));
    assert_eq!(server.downloads.load(Relaxed), 0);
}
