//! Estado del reproductor: traduce las propiedades de libmpv a datos para la interfaz.

use crate::mpv::{Event, Events, Format, Mpv, Value};
use crate::store::{Entry, Store};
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
pub const MIN_SUB_SCALE: f64 = 0.5;
pub const MAX_SUB_SCALE: f64 = 2.5;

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
    /// Imagen fija, como la carátula de una canción.
    pub image: bool,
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

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct AudioDevice {
    pub name: String,
    pub description: String,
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

/// Los retardos se ajustan en pasos de centésimas, sin arrastrar errores de redondeo.
fn round_delay(seconds: f64) -> f64 {
    let rounded = (seconds.clamp(-60.0, 60.0) * 100.0).round() / 100.0;
    // Evita mostrar «-0,0».
    rounded + 0.0
}

/// Número con coma decimal.
pub fn decimal(value: f64, digits: usize) -> String {
    format!("{value:.digits$}").replace('.', ",")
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
    pub path: String,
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
    pub sub_delay: f64,
    pub audio_delay: f64,
    pub audio_devices: Vec<AudioDevice>,
}

impl State {
    pub fn selected(&self, kind: &str) -> Option<&Track> {
        self.tracks_of(kind).find(|t| t.selected)
    }

    /// Hay imagen en movimiento, no solo una carátula.
    pub fn has_video(&self) -> bool {
        self.selected("video").is_some_and(|t| !t.image)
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
    ("path", Format::Text, |s, v| s.path = string(v)),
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
    ("sub-delay", Format::Double, |s, v| s.sub_delay = num(v)),
    ("audio-delay", Format::Double, |s, v| s.audio_delay = num(v)),
    ("audio-device-list", Format::Text, |s, v| s.audio_devices = output_devices(&string(v))),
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

/// Dispositivos reales: descarta «auto» y los controladores genéricos, que no llevan identificador.
fn output_devices(json: &str) -> Vec<AudioDevice> {
    let mut devices: Vec<AudioDevice> = serde_json::from_str(json).unwrap_or_default();
    devices.retain(|d| d.name.contains('/'));
    devices
}

/// Decide si merece la pena continuar un archivo por donde se dejó.
///
/// Las canciones empiezan siempre desde el principio; los audiolibros y pódcast, no.
fn resume_position(position: f64, duration: f64, has_video: bool) -> f64 {
    let long_enough = duration >= if has_video { 60.0 } else { 600.0 };
    let started = position >= 10.0;
    let unfinished = position < duration * 0.95;
    if long_enough && started && unfinished { position } else { 0.0 }
}

pub struct Player {
    mpv: Arc<Mpv>,
    events: Events,
    /// Prepara la salida de vídeo la primera vez que hace falta: cargar el decodificador de la
    /// tarjeta gráfica ocupa cientos de megas, que sobran en reposo o al escuchar música.
    pub video_output: Option<Box<dyn FnOnce() -> Result<(), String>>>,
    pub state: State,
    pub store: Store,
    pub error: Option<String>,
    /// Aviso para el usuario que no es un error.
    pub notice: Option<String>,
    /// Archivo en curso, con su avance.
    current: Option<Entry>,
    /// Subtítulos que se añadirán al archivo que se está abriendo.
    pending_subtitles: Vec<String>,
    /// El archivo en curso tiene imagen en movimiento.
    moving: bool,
    loaded: bool,
    device: String,
    save_failed: bool,
}

impl Player {
    pub fn new(mpv: Arc<Mpv>, events: Events, store: Store) -> Result<Self, String> {
        let settings = &store.settings;
        mpv.set_now("volume", &settings.volume.clamp(0.0, MAX_VOLUME).to_string())?;
        mpv.set_now("sub-scale", &settings.sub_scale.clamp(MIN_SUB_SCALE, MAX_SUB_SCALE).to_string())?;
        mpv.hook("on_load")?;
        mpv.hook("on_preloaded")?;
        for (id, (name, format, _)) in PROPERTIES.iter().enumerate() {
            mpv.observe(id as u64, name, *format)?;
        }
        let state = State {
            idle: true,
            volume: settings.volume,
            speed: 1.0,
            // Se necesita ya, para no empezar a sonar por el dispositivo equivocado.
            audio_devices: output_devices(&mpv.get("audio-device-list").unwrap_or_default()),
            ..State::default()
        };
        let mut player = Self {
            mpv,
            events,
            video_output: None,
            state,
            store,
            error: None,
            notice: None,
            current: None,
            pending_subtitles: Vec::new(),
            moving: false,
            loaded: false,
            device: "auto".into(),
            save_failed: false,
        };
        player.apply_audio_device();
        Ok(player)
    }

    /// Procesa los eventos pendientes sin esperar.
    pub fn update(&mut self) {
        while let Some(event) = self.events.next(0.0) {
            match event {
                Event::Property { id, value } => self.apply_property(id as usize, value),
                Event::Hook { name, id } => {
                    match name.as_str() {
                        "on_load" => self.prepare_file(),
                        _ => self.prepare_video(),
                    }
                    if let Err(e) = self.mpv.hook_continue(id) {
                        self.error = Some(e);
                    }
                }
                Event::FileLoaded => {
                    self.loaded = true;
                    // Al repetir el mismo archivo no llega ningún cambio de ruta.
                    if self.current.is_none() {
                        self.start_entry();
                    }
                    for path in std::mem::take(&mut self.pending_subtitles) {
                        self.add_subtitle(&path);
                    }
                }
                Event::EndFile { error } => {
                    self.remember();
                    self.current = None;
                    self.loaded = false;
                    self.save();
                    if let Some(reason) = error {
                        self.fail("No se pudo reproducir el archivo", reason);
                    }
                }
                Event::CommandFailed(reason) => self.fail("No se pudo completar la acción", reason),
                Event::Log(line) => eprintln!("[mpv] {line}"),
                Event::Shutdown => {}
            }
        }
    }

    fn apply_property(&mut self, id: usize, value: Value) {
        let Some((name, _, apply)) = PROPERTIES.get(id) else { return };
        let available = value != Value::Unavailable;
        apply(&mut self.state, value);
        match *name {
            "path" if available => self.start_entry(),
            "audio-device-list" => self.apply_audio_device(),
            // La lista se vacía antes de que llegue el aviso de cierre del archivo.
            "track-list" if !self.state.tracks.is_empty() => self.moving = self.state.has_video(),
            // Al cerrar un archivo estas propiedades desaparecen: se conserva el último valor útil.
            "time-pos" | "duration" | "media-title" if available => {
                let state = &self.state;
                if let Some(entry) = &mut self.current {
                    match *name {
                        "time-pos" => entry.position = state.time,
                        "duration" => entry.duration = state.duration,
                        _ => entry.title.clone_from(&state.title),
                    }
                }
            }
            _ => {}
        }
    }

    /// Antes de abrir cada archivo, recupera su posición y sus retardos.
    fn prepare_file(&mut self) {
        let path = self.mpv.get("path").unwrap_or_default();
        let entry = self.store.settings.entry(&path).cloned().unwrap_or_default();
        let mut set = |name: &str, value: f64| {
            // «file-local» hace que el motor restaure el valor global al terminar el archivo.
            if let Err(e) = self.mpv.set_now(&format!("file-local-options/{name}"), &value.to_string()) {
                self.error = Some(e);
            }
        };
        set("sub-delay", entry.sub_delay);
        set("audio-delay", entry.audio_delay);
        if entry.position > 0.0 {
            set("start", entry.position);
            let time = format_time(entry.position);
            self.notice = Some(format!("Continúa en {time}. Pulsa 0 para empezar desde el principio."));
        }
    }

    /// Las pistas ya se conocen, pero todavía no se ha empezado a decodificar.
    fn prepare_video(&mut self) {
        let tracks = self.mpv.get("track-list").unwrap_or_default();
        let tracks: Vec<Track> = serde_json::from_str(&tracks).unwrap_or_default();
        if tracks.iter().any(|t| t.kind == "video")
            && let Some(prepare) = self.video_output.take()
            && let Err(e) = prepare()
        {
            self.error = Some(e);
        }
    }

    fn start_entry(&mut self) {
        let path = &self.state.path;
        if path.is_empty() || self.current.as_ref().is_some_and(|c| &c.path == path) {
            return;
        }
        let known = self.store.settings.entry(path).cloned().unwrap_or_default();
        self.current = Some(Entry { path: path.clone(), ..known });
    }

    /// Anota en el historial el archivo en curso y por dónde va.
    fn remember(&mut self) {
        let Some(mut entry) = self.current.clone().filter(|_| self.loaded) else { return };
        entry.position = resume_position(entry.position, entry.duration, self.moving);
        self.store.settings.record(entry);
    }

    /// Guarda en disco el avance, el historial y los ajustes.
    pub fn save(&mut self) {
        self.remember();
        self.store.settings.volume = self.state.volume;
        let result = self.store.save();
        // Se avisa una sola vez: se guarda a menudo y el fallo suele repetirse.
        if let Err(e) = &result
            && !self.save_failed
        {
            self.error = Some(format!("No se pudieron guardar los ajustes: {e}"));
        }
        self.save_failed = result.is_err();
    }

    pub fn clear_history(&mut self) {
        self.store.settings.history.clear();
        self.save();
    }

    /// Usa el dispositivo elegido si está conectado y, si no, el predeterminado.
    fn apply_audio_device(&mut self) {
        let chosen = self.store.settings.audio_device.as_deref();
        let target = chosen
            .filter(|c| self.state.audio_devices.iter().any(|d| d.name == *c))
            .unwrap_or("auto")
            .to_owned();
        if target != self.device {
            self.set_text("audio-device", &target);
            self.device = target;
        }
    }

    pub fn set_audio_device(&mut self, name: Option<String>) {
        self.store.settings.audio_device = name;
        self.apply_audio_device();
        self.save();
    }

    pub fn set_sub_scale(&mut self, scale: f64) {
        let scale = (scale.clamp(MIN_SUB_SCALE, MAX_SUB_SCALE) * 10.0).round() / 10.0;
        self.store.settings.sub_scale = scale;
        self.set("sub-scale", Value::Double(scale));
    }

    pub fn set_sub_delay(&mut self, seconds: f64) {
        self.state.sub_delay = round_delay(seconds);
        self.set("sub-delay", Value::Double(self.state.sub_delay));
        if let Some(entry) = &mut self.current {
            entry.sub_delay = self.state.sub_delay;
        }
    }

    pub fn set_audio_delay(&mut self, seconds: f64) {
        self.state.audio_delay = round_delay(seconds);
        self.set("audio-delay", Value::Double(self.state.audio_delay));
        if let Some(entry) = &mut self.current {
            entry.audio_delay = self.state.audio_delay;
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
        for (i, item) in items.iter().enumerate() {
            // «append-play» empieza a reproducir si no había nada en marcha.
            let mode = match (append, i) {
                (true, _) => "append-play",
                (false, 0) => "replace",
                (false, _) => "append",
            };
            self.command(&["loadfile", item, mode]);
        }
        if !append && !items.is_empty() {
            self.resume();
        }
    }

    /// Abre archivos y añade `subtitles` al primero en cuanto esté cargado.
    pub fn open_with_subtitles(&mut self, items: &[String], subtitles: Vec<String>) {
        self.open(items, false);
        self.pending_subtitles = subtitles;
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
    fn resumes_only_unfinished_long_files() {
        assert_eq!(resume_position(600.0, 6000.0, true), 600.0);
        assert_eq!(resume_position(5.0, 6000.0, true), 0.0);
        assert_eq!(resume_position(5900.0, 6000.0, true), 0.0);
        assert_eq!(resume_position(100.0, 200.0, false), 0.0);
        assert_eq!(resume_position(100.0, 3600.0, false), 100.0);
        // En directo no hay duración.
        assert_eq!(resume_position(100.0, 0.0, true), 0.0);
    }

    #[test]
    fn rounds_delays_without_negative_zero() {
        assert_eq!(decimal(round_delay(0.1 + 0.2), 2), "0,30");
        assert_eq!(decimal(round_delay(0.1 - 0.1000001), 1), "0,0");
        assert_eq!(round_delay(1e9), 60.0);
    }

    #[test]
    fn lists_only_real_audio_devices() {
        let json = r#"[{"name":"auto","description":"Auto"},{"name":"wasapi/{1}","description":"Casco"},
            {"name":"openal","description":"x"}]"#;
        let devices = output_devices(json);
        assert_eq!(devices.len(), 1);
        assert_eq!(devices[0].description, "Casco");
    }

    #[test]
    fn matches_extensions_ignoring_case() {
        assert!(has_extension(Path::new("a/B.SRT"), SUBTITLE_EXTENSIONS));
        assert!(!has_extension(Path::new("srt"), SUBTITLE_EXTENSIONS));
    }
}
