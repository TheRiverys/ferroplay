//! La salida de vídeo, que ocupa mucha memoria, solo se prepara cuando hay algo que mostrar.

mod common;

use common::{player, samples, wait};
use ferroplay::store::Settings;
use std::cell::Cell;
use std::rc::Rc;

#[test]
fn video_output_waits_for_the_first_video() {
    let Some(dir) = samples() else { return };
    let file = |name: &str| dir.join(name).to_string_lossy().into_owned();
    let prepared = Rc::new(Cell::new(0));
    let count = Rc::clone(&prepared);
    let mut p = player(Settings::default());
    p.video_output = Some(Box::new(move || {
        count.set(count.get() + 1);
        Ok(())
    }));

    p.open(&[file("flac.flac")], false);
    wait(&mut p, "canción en marcha", |p| p.state.time > 0.2);
    assert_eq!(prepared.get(), 0);

    for name in ["h264_aac.mp4", "pistas.mkv"] {
        p.open(&[file(name)], false);
        wait(&mut p, name, |p| p.state.path.ends_with(name) && p.state.time > 0.2);
        assert_eq!(prepared.get(), 1);
    }
}
