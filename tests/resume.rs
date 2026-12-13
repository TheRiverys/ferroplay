//! Comprueba con el motor real que cada archivo recupera su posición y sus retardos.

mod common;

use common::{player, samples, wait};
use ferroplay::store::{Entry, Settings};

#[test]
fn restores_each_file_and_leaves_the_next_untouched() {
    let Some(dir) = samples() else { return };
    let first = dir.join("pistas.mkv").to_string_lossy().into_owned();
    let second = dir.join("h264_aac.mp4").to_string_lossy().into_owned();

    let mut settings = Settings { volume: 35.0, ..Settings::default() };
    settings.record(Entry {
        path: first.clone(),
        position: 3.0,
        sub_delay: 0.5,
        audio_delay: -0.25,
        ..Entry::default()
    });
    let mut p = player(settings);
    p.open(&[first.clone(), second.clone()], false);

    wait(&mut p, "primer archivo en marcha", |p| p.state.time > 0.0);
    assert!(p.state.time >= 2.9, "empezó en {}", p.state.time);
    assert!(p.notice.as_deref().is_some_and(|n| n.contains("0:03")));
    wait(&mut p, "retardos del primero", |p| p.state.sub_delay == 0.5 && p.state.audio_delay == -0.25);
    wait(&mut p, "volumen guardado", |p| p.state.volume == 35.0);
    // Un cambio hecho durante la reproducción se queda en este archivo.
    p.set_sub_delay(1.25);

    wait(&mut p, "segundo archivo en marcha", |p| p.state.path == second && p.state.time > 0.0);
    assert!(p.state.time < 1.5, "empezó en {}", p.state.time);
    wait(&mut p, "retardos a cero", |p| p.state.sub_delay == 0.0 && p.state.audio_delay == 0.0);
    assert_eq!(p.store.settings.entry(&first).unwrap().sub_delay, 1.25);

    p.save();
    assert_eq!(p.store.settings.history[0].path, second);
    assert_eq!(p.store.settings.history[1].path, first);
    assert!(p.store.settings.history[0].duration > 4.0);

    p.command(&["playlist-prev"]);
    wait(&mut p, "vuelta al primero", |p| p.state.path == first && p.state.sub_delay == 1.25);
}

#[test]
fn remembers_where_a_video_was_left() {
    let Some(dir) = samples() else { return };
    let long = dir.join("largo.mp4").to_string_lossy().into_owned();
    let other = dir.join("wav.wav").to_string_lossy().into_owned();
    let mut p = player(Settings::default());
    p.open(&[long.clone(), other.clone()], false);
    wait(&mut p, "vídeo en marcha", |p| p.state.time > 0.0);
    p.seek_to(40.0, true);
    wait(&mut p, "salto", |p| p.state.time >= 40.0);
    p.next();
    wait(&mut p, "canción en marcha", |p| p.state.path == other && p.state.time > 0.0);
    let saved = p.store.settings.entry(&long).unwrap().position;
    assert!((40.0..45.0).contains(&saved), "guardó {saved}");

    p.command(&["playlist-prev"]);
    wait(&mut p, "reanudado", |p| p.state.path == long && p.state.time > 0.0);
    assert!(p.state.time >= saved - 0.1, "reanudó en {}", p.state.time);

    // Al verlo entero, la próxima vez empieza desde el principio.
    p.seek_to(89.0, true);
    wait(&mut p, "final", |p| p.state.path == other);
    assert_eq!(p.store.settings.entry(&long).unwrap().position, 0.0);
}

#[test]
fn unplayable_files_stay_out_of_the_history() {
    let path = std::env::temp_dir().join(format!("ferroplay-roto-{}.mp4", std::process::id()));
    std::fs::write(&path, b"esto no es un video").unwrap();
    let mut p = player(Settings::default());
    p.open(&[path.to_string_lossy().into_owned()], false);
    wait(&mut p, "error", |p| p.error.is_some());
    std::fs::remove_file(&path).unwrap();
    assert!(p.store.settings.history.is_empty());
}

#[test]
fn adds_subtitles_dropped_together_with_the_video() {
    let Some(dir) = samples() else { return };
    let srt = std::env::temp_dir().join(format!("ferroplay-{}.srt", std::process::id()));
    std::fs::write(&srt, "1\n00:00:00,000 --> 00:00:04,000\nHola\n").unwrap();
    let video = dir.join("h264_aac.mp4").to_string_lossy().into_owned();
    let mut p = player(Settings::default());
    p.open_with_subtitles(&[video.clone(), video], vec![srt.to_string_lossy().into_owned()]);
    wait(&mut p, "subtítulo activo", |p| p.state.selected("sub").is_some());
    // El segundo vídeo de la lista no los hereda.
    p.next();
    wait(&mut p, "segundo vídeo", |p| {
        p.state.playlist.get(1).is_some_and(|i| i.current) && p.state.time > 0.0
    });
    assert!(p.state.tracks_of("sub").next().is_none());
    std::fs::remove_file(&srt).unwrap();
}
