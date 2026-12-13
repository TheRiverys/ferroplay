//! Estado del reproductor: traduce las propiedades de libmpv a datos para la interfaz.

use crate::mpv::{Event, Events, Format, Mpv, Value};
use serde::Deserialize;
use std::path::Path;
use std::sync::Arc;

/// Extensiones ofrecidas en el diálogo de abrir. libmpv identifica el formato por su contenido.
pub const MEDIA_EXTENSIONS: &[&str] = &[
    "mp4", "m4v", "mkv", "webm", "avi", "mov", "wmv", "asf", "flv", "f4v", "ts", "m2ts", "mts", "mpg",
    "mpeg", "m2v", "vob", "ogv", "ogg", "ogm", "3gp", "3g2", "mxf", "rm", "rmvb", "divx", "y4m", "ivf",
    "mp3", "m4a", "aac", "flac", "wav", "opus", "wma", "ac3", "eac3", "dts", "thd", "mka", "aiff", "aif",
    "ape", "wv", "tta", "mp2", "m3u", "m3u8", "pls",
];
pub const SUBTITLE_EXTENSIONS: &[&str] = &["srt", "ass", "ssa", "vtt", "sub", "idx", "sup"];

pub const MAX_VOLUME: f64 = 130.0;

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Track {
    pub id: i64,
    #[serde(rename = "type")]
    pub kind: String,
    pub title: Option<String>,
    pub lang: Option<String>,
    pub codec: Option<String>,
    pub selected: bool,
    #[serde(rename = "demux-samplerate")]
    pub sample_rate: f64,
    #[serde(rename = "demux-channels")]
    pub channels: Option<String>,
}

impl Track {
    pub fn label(&self) -> String {
        let mut parts: Vec<String> = self.title.iter().cloned().collect();
        parts.extend(self.lang.as_ref().map(|l| l.to_uppercase()));
        if parts.is_empty() {
            parts.push(format!("Pista {}", self.id));
        }
        parts.extend(self.codec.as_deref().map(codec_name));
        parts.join(" · ")
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct PlaylistItem {
    pub filename: String,
    pub title: Option<String>,
    pub current: bool,
}

impl PlaylistItem {
    pub fn label(&self) -> String {
        self.title.clone().unwrap_or_else(|| {
            Path::new(&self.filename)
                .file_name()
                .map_or_else(|| self.filename.clone(), |n| n.to_string_lossy().into_owned())
        })
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Chapter {
    pub title: Option<String>,
    pub time: f64,
}

/// Nombre habitual de un códec a partir del identificador de FFmpeg.
pub fn codec_name(id: &str) -> String {
    match id {
        "h264" => "H.264",
        "hevc" => "H.265",
        "mpeg2video" => "MPEG-2",
        "mpeg4" => "MPEG-4",
        "vc1" => "VC-1",
        "prores" => "ProRes",
        "opus" => "Opus",
        "vorbis" => "Vorbis",
        "ac3" => "Dolby Digital",
        "eac3" => "Dolby Digital Plus",
        "truehd" => "Dolby TrueHD",
        "subrip" => "SRT",
        "hdmv_pgs_subtitle" => "PGS",
        "dvd_subtitle" => "VobSub",
        other if other.starts_with("pcm_") => "PCM",
        other => return other.to_uppercase(),
    }
    .to_owned()
}

pub fn format_time(seconds: f64) -> String {
    let t = if seconds.is_finite() { seconds.max(0.0) as u64 } else { 0 };
    let (h, m, s) = (t / 3600, t / 60 % 60, t % 60);
    if h > 0 { format!("{h}:{m:02}:{s:02}") } else { format!("{m}:{s:02}") }
}

pub fn has_extension(path: &Path, list: &[&str]) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| list.iter().any(|x| x.eq_ignore_ascii_case(e)))
}

#[derive(Clone, Debug, Default)]
pub struct State {
    pub idle: bool,
    pub paused: bool,
    pub eof: bool,
    pub buffering: bool,
    pub time: f64,
    pub duration: f64,
    pub cached_until: f64,
    pub volume: f64,
    pub muted: bool,
    pub speed: f64,
    pub title: String,
    pub hwdec: String,
    pub width: f64,
    pub height: f64,
    pub fps: f64,
    pub dropped: f64,
    pub gamma: String,
    pub loop_file: bool,
    pub tracks: Vec<Track>,
    pub playlist: Vec<PlaylistItem>,
    pub chapters: Vec<Chapter>,
}

impl State {
    pub fn selected(&self, kind: &str) -> Option<&Track> {
        self.tracks_of(kind).find(|t| t.selected)
    }

    pub fn tracks_of(&self, kind: &str) -> impl Iterator<Item = &Track> {
        self.tracks.iter().filter(move |t| t.kind == kind)
    }
}

fn flag(v: Value) -> bool {
    v == Value::Flag(true)
}

fn num(v: Value) -> f64 {
    if let Value::Double(v) = v { v } else { 0.0 }
}

fn string(v: Value) -> String {
    if let Value::Text(v) = v { v } else { String::new() }
}

fn json<T: serde::de::DeserializeOwned>(v: Value) -> Vec<T> {
    serde_json::from_str(&string(v)).unwrap_or_default()
}

type Apply = fn(&mut State, Value);

/// Propiedades observadas; el índice es el identificador que devuelve libmpv.
const PROPERTIES: &[(&str, Format, Apply)] = &[
    ("idle-active", Format::Flag, |s, v| s.idle = flag(v)),
    ("pause", Format::Flag, |s, v| s.paused = flag(v)),
    ("eof-reached", Format::Flag, |s, v| s.eof = flag(v)),
    ("paused-for-cache", Format::Flag, |s, v| s.buffering = flag(v)),
    ("time-pos", Format::Double, |s, v| s.time = num(v)),
    ("duration", Format::Double, |s, v| s.duration = num(v)),
    ("demuxer-cache-time", Format::Double, |s, v| s.cached_until = num(v)),
    ("volume", Format::Double, |s, v| s.volume = num(v)),
    ("mute", Format::Flag, |s, v| s.muted = flag(v)),
    ("speed", Format::Double, |s, v| s.speed = num(v)),
    ("media-title", Format::Text, |s, v| s.title = string(v)),
    ("hwdec-current", Format::Text, |s, v| s.hwdec = string(v)),
    ("video-params/w", Format::Double, |s, v| s.width = num(v)),
    ("video-params/h", Format::Double, |s, v| s.height = num(v)),
    ("container-fps", Format::Double, |s, v| s.fps = num(v)),
    ("frame-drop-count", Format::Double, |s, v| s.dropped = num(v)),
    ("video-params/gamma", Format::Text, |s, v| s.gamma = string(v)),
    ("loop-file", Format::Text, |s, v| s.loop_file = !matches!(string(v).as_str(), "" | "no")),
    ("track-list", Format::Text, |s, v| s.tracks = json(v)),
    ("playlist", Format::Text, |s, v| s.playlist = json(v)),
    ("chapter-list", Format::Text, |s, v| s.chapters = json(v)),
];

/// Opciones comunes del motor, sin las de salida de vídeo y audio.
pub const BASE_OPTIONS: &[(&str, &str)] = &[
    // No heredar la configuración ni los scripts de una instalación de mpv.
    ("config", "no"),
    ("load-scripts", "no"),
    ("ytdl", "no"),
    ("osc", "no"),
    ("terminal", "no"),
    ("input-default-bindings", "no"),
    ("idle", "yes"),
    ("keep-open", "yes"),
    ("osd-level", "0"),
    // Carga también subtítulos externos con nombre parecido al del vídeo.
    ("sub-auto", "fuzzy"),
    ("volume-max", "130"),
    ("audio-client-name", "FerroPlay"),
];

pub struct Player {
    mpv: Arc<Mpv>,
    events: Events,
    pub state: State,
    pub error: Option<String>,
}

impl Player {
    pub fn new(mpv: Arc<Mpv>, events: Events) -> Result<Self, String> {
        for (id, (name, format, _)) in PROPERTIES.iter().enumerate() {
            mpv.observe(id as u64, name, *format)?;
        }
        let state = State { idle: true, volume: 100.0, speed: 1.0, ..State::default() };
        Ok(Self { mpv, events, state, error: None })
    }

    /// Procesa los eventos pendientes sin esperar.
    pub fn update(&mut self) {
        while let Some(event) = self.events.next(0.0) {
            match event {
                Event::Property { id, value } => {
                    if let Some((_, _, apply)) = PROPERTIES.get(id as usize) {
                        apply(&mut self.state, value);
                    }
                }
                Event::EndFile { error: Some(reason) } => {
                    self.fail("No se pudo reproducir el archivo", reason)
                }
                Event::CommandFailed(reason) => self.fail("No se pudo completar la acción", reason),
                Event::Log(line) => eprintln!("[mpv] {line}"),
                Event::FileLoaded | Event::EndFile { error: None } | Event::Shutdown => {}
            }
        }
    }

    fn fail(&mut self, what: &str, reason: String) {
        let detail = match reason.as_str() {
            "unrecognized file format" => "el formato no se reconoce o el archivo está dañado.",
            "loading failed" => "no existe o no se puede acceder a él.",
            "no audio or video data played" => "no contiene vídeo ni audio reproducible.",
            other => other,
        };
        self.error = Some(format!("{what}: {detail}"));
    }

    pub fn command(&mut self, args: &[&str]) {
        if let Err(e) = self.mpv.command(args) {
            self.error = Some(e);
        }
    }

    pub fn set(&mut self, name: &str, value: Value) {
        if let Err(e) = self.mpv.set(name, &value) {
            self.error = Some(e);
        }
    }

    pub fn set_text(&mut self, name: &str, value: &str) {
        self.set(name, Value::Text(value.to_owned()));
    }

    /// Abre rutas o direcciones. Con `append` las añade al final de la lista.
    pub fn open(&mut self, items: &[String], append: bool) {
        let append = append && !self.state.idle;
        for (i, item) in items.iter().enumerate() {
            let mode = if append || i > 0 { "append" } else { "replace" };
            self.command(&["loadfile", item, mode]);
        }
        if !append && !items.is_empty() {
            self.resume();
        }
    }

    pub fn add_subtitle(&mut self, path: &str) {
        self.command(&["sub-add", path, "select"]);
    }

    fn resume(&mut self) {
        self.set("pause", Value::Flag(false));
    }

    pub fn toggle_pause(&mut self) {
        if self.state.eof {
            self.seek_to(0.0, true);
            self.resume();
        } else {
            self.set("pause", Value::Flag(!self.state.paused));
        }
    }

    pub fn toggle_mute(&mut self) {
        self.set("mute", Value::Flag(!self.state.muted));
    }

    pub fn seek_to(&mut self, time: f64, exact: bool) {
        let mode = if exact { "absolute+exact" } else { "absolute+keyframes" };
        self.command(&["seek", &format!("{time:.3}"), mode]);
    }

    pub fn seek_by(&mut self, delta: f64) {
        self.command(&["seek", &format!("{delta:.3}"), "relative+exact"]);
    }

    pub fn next(&mut self) {
        self.command(&["playlist-next"]);
        self.resume();
    }

    pub fn previous(&mut self) {
        // Como en otros reproductores: tras unos segundos, «anterior» vuelve al inicio.
        let first = self.state.playlist.first().is_none_or(|p| p.current);
        if self.state.time > 3.0 || first {
            self.seek_to(0.0, true);
        } else {
            self.command(&["playlist-prev"]);
        }
        self.resume();
    }

    pub fn play_index(&mut self, index: usize) {
        self.command(&["playlist-play-index", &index.to_string()]);
        self.resume();
    }

    pub fn has_next(&self) -> bool {
        !self.state.idle && self.state.playlist.last().is_some_and(|p| !p.current)
    }

    pub fn set_volume(&mut self, volume: f64) {
        self.state.volume = volume.clamp(0.0, MAX_VOLUME);
        self.set("volume", Value::Double(self.state.volume));
        if self.state.muted && volume > 0.0 {
            self.set("mute", Value::Flag(false));
        }
    }

    pub fn set_speed(&mut self, speed: f64) {
        self.state.speed = speed.clamp(0.25, 4.0);
        self.set("speed", Value::Double(self.state.speed));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_time() {
        assert_eq!(format_time(0.0), "0:00");
        assert_eq!(format_time(65.9), "1:05");
        assert_eq!(format_time(3661.0), "1:01:01");
        assert_eq!(format_time(f64::NAN), "0:00");
    }

    #[test]
    fn labels_tracks() {
        let json = r#"[{"id":2,"type":"audio","lang":"spa","codec":"eac3","selected":true,"x":1}]"#;
        let tracks: Vec<Track> = serde_json::from_str(json).unwrap();
        assert_eq!(tracks[0].label(), "SPA · Dolby Digital Plus");
        assert_eq!(Track { id: 3, ..Track::default() }.label(), "Pista 3");
    }

    #[test]
    fn matches_extensions_ignoring_case() {
        assert!(has_extension(Path::new("a/B.SRT"), SUBTITLE_EXTENSIONS));
        assert!(!has_extension(Path::new("srt"), SUBTITLE_EXTENSIONS));
    }
}
