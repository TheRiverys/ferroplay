//! Decodifica de principio a fin cada muestra de `samples/` y comprueba sus códecs.
//!
//! Genera antes las muestras con `scripts/make-samples.ps1`.

use ferroplay::mpv::{Event, Format, Mpv, Value};
use ferroplay::player::{BASE_OPTIONS, Track};
use std::path::Path;
use std::time::{Duration, Instant};

/// Archivo, códec de vídeo, códec de audio y número de pistas de subtítulos.
const SAMPLES: &[(&str, Option<&str>, Option<&str>, usize)] = &[
    ("h264_aac.mp4", Some("h264"), Some("aac"), 0),
    ("h264_10bit_flac.mkv", Some("h264"), Some("flac"), 0),
    ("hevc_eac3.mp4", Some("hevc"), Some("eac3"), 0),
    ("hevc_hdr10_truehd.mkv", Some("hevc"), Some("truehd"), 0),
    ("av1_opus.webm", Some("av1"), Some("opus"), 0),
    ("vp8_vorbis.webm", Some("vp8"), Some("vorbis"), 0),
    ("vp9_opus.webm", Some("vp9"), Some("opus"), 0),
    ("mpeg2_ac3.ts", Some("mpeg2video"), Some("ac3"), 0),
    ("mpeg2_mp2.mpg", Some("mpeg2video"), Some("mp2"), 0),
    ("xvid_mp3.avi", Some("mpeg4"), Some("mp3"), 0),
    ("wmv2_wma.wmv", Some("wmv2"), Some("wmav2"), 0),
    ("prores_pcm.mov", Some("prores"), Some("pcm_s24le"), 0),
    ("mjpeg_pcm.avi", Some("mjpeg"), Some("pcm_s16le"), 0),
    ("flv1_mp3.flv", Some("flv1"), Some("mp3"), 0),
    ("h264_dts.mkv", Some("h264"), Some("dts"), 0),
    ("alac.m4a", None, Some("alac"), 0),
    ("mp3.mp3", None, Some("mp3"), 0),
    ("flac.flac", None, Some("flac"), 0),
    ("vorbis.ogg", None, Some("vorbis"), 0),
    ("wav.wav", None, Some("pcm_s16le"), 0),
    ("pistas.mkv", Some("h264"), Some("aac"), 2),
];

struct Played {
    video: Option<String>,
    audio: Option<String>,
    subtitles: usize,
    last_time: f64,
    last_audio_time: f64,
    errors: Vec<String>,
}

fn play(path: &Path) -> Result<Played, String> {
    let mut options: Vec<_> = BASE_OPTIONS.iter().copied().filter(|(n, _)| *n != "keep-open").collect();
    // Sin ventana ni altavoces, pero a velocidad real: sin ella el avance no se puede medir con fiabilidad.
    options.extend([("vo", "null"), ("ao", "null")]);
    let (mpv, mut events) = Mpv::new(&options, None)?;
    mpv.observe(1, "track-list", Format::Text)?;
    mpv.observe(2, "audio-pts", Format::Double)?;
    mpv.observe(3, "time-pos", Format::Double)?;
    mpv.command(&["loadfile", &path.to_string_lossy()])?;

    let mut out = Played {
        video: None,
        audio: None,
        subtitles: 0,
        last_time: 0.0,
        last_audio_time: 0.0,
        errors: Vec::new(),
    };
    let deadline = Instant::now() + Duration::from_secs(60);
    while Instant::now() < deadline {
        match events.next(1.0) {
            Some(Event::Property { id: 1, value: Value::Text(json) }) => {
                let tracks: Vec<Track> = serde_json::from_str(&json).map_err(|e| e.to_string())?;
                // Al terminar, la lista queda vacía: se conserva la última con contenido.
                if !tracks.is_empty() {
                    let codec = |kind: &str| {
                        tracks.iter().find(|t| t.kind == kind && t.selected).and_then(|t| t.codec.clone())
                    };
                    (out.video, out.audio) = (codec("video"), codec("audio"));
                    out.subtitles = tracks.iter().filter(|t| t.kind == "sub").count();
                }
            }
            Some(Event::Property { id: 2, value: Value::Double(t) }) => {
                out.last_audio_time = out.last_audio_time.max(t);
            }
            Some(Event::Property { id: 3, value: Value::Double(t) }) => {
                out.last_time = out.last_time.max(t);
            }
            Some(Event::Log(line)) => out.errors.push(line),
            Some(Event::CommandFailed(e)) => return Err(e),
            Some(Event::EndFile { error: Some(e) }) => return Err(format!("{e} {:?}", out.errors)),
            Some(Event::EndFile { error: None }) => return Ok(out),
            _ => {}
        }
    }
    Err("no terminó a tiempo".into())
}

#[test]
fn plays_every_sample() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("samples");
    if !dir.exists() {
        eprintln!("Sin muestras: ejecuta scripts/make-samples.ps1 para comprobar los códecs.");
        return;
    }
    let results: Vec<_> = std::thread::scope(|scope| {
        let threads: Vec<_> = SAMPLES.iter().map(|s| (s, scope.spawn(|| play(&dir.join(s.0))))).collect();
        threads.into_iter().map(|(s, t)| (s, t.join().unwrap())).collect()
    });
    let mut failures = Vec::new();
    for (&(name, video, audio, subtitles), result) in results {
        let mut problems = Vec::new();
        match result {
            Err(e) => problems.push(e),
            Ok(p) => {
                println!(
                    "{name}: {:?} {:?} t={:.2} a={:.2}",
                    p.video, p.audio, p.last_time, p.last_audio_time
                );
                if p.video.as_deref() != video || p.audio.as_deref() != audio {
                    problems.push(format!("códecs {:?} / {:?}", p.video, p.audio));
                }
                if p.subtitles != subtitles {
                    problems.push(format!("{} subtítulos", p.subtitles));
                }
                // Las muestras duran cinco segundos.
                if p.last_time < 4.0 {
                    problems.push(format!("solo avanzó hasta {:.2} s", p.last_time));
                }
                if audio.is_some() && p.last_audio_time < 4.0 {
                    problems.push(format!("el audio solo avanzó hasta {:.2} s", p.last_audio_time));
                }
                problems.extend(p.errors);
            }
        }
        if !problems.is_empty() {
            failures.push(format!("{name}: {}", problems.join("; ")));
        }
    }
    assert!(failures.is_empty(), "\n{}", failures.join("\n"));
}

#[test]
fn reports_unplayable_files() {
    let path = std::env::temp_dir().join(format!("ferroplay-{}.mp4", std::process::id()));
    std::fs::write(&path, b"esto no es un video").unwrap();
    let result = play(&path);
    std::fs::remove_file(&path).unwrap();
    assert!(result.is_err());
}
