//! Motor real sin ventana ni sonido, para las pruebas.

use ferroplay::mpv::Mpv;
use ferroplay::player::{BASE_OPTIONS, Player};
use ferroplay::store::{Settings, Store};
use std::path::PathBuf;
use std::time::{Duration, Instant};

pub fn player(settings: Settings) -> Player {
    let mut options = BASE_OPTIONS.to_vec();
    options.extend([("vo", "null"), ("ao", "null")]);
    let (mpv, events) = Mpv::new(&options, None).unwrap();
    Player::new(mpv, events, Store::in_memory(settings)).unwrap()
}

/// Avanza hasta que se cumpla `done`, con un límite de tiempo.
pub fn wait(player: &mut Player, what: &str, done: impl Fn(&Player) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(15);
    while !done(player) {
        assert!(Instant::now() < deadline, "no llegó a: {what} ({:?})", player.state);
        player.update();
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// Carpeta de `scripts/make-samples.ps1`. Sin ella, la prueba se omite.
pub fn samples() -> Option<PathBuf> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("samples");
    if !dir.exists() {
        eprintln!("Sin muestras: ejecuta scripts/make-samples.ps1 para hacer esta prueba.");
        return None;
    }
    Some(dir)
}
