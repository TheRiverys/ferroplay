//! Ajustes e historial que se conservan entre sesiones, en un único archivo JSON.

use crate::NAME;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::{env, fs, io};

const MAX_HISTORY: usize = 200;

/// Un archivo abierto alguna vez.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Entry {
    pub path: String,
    pub title: String,
    /// Segundos por los que continuar; 0 significa desde el principio.
    pub position: f64,
    pub duration: f64,
    pub sub_delay: f64,
    pub audio_delay: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct WindowSize {
    pub width: f32,
    pub height: f32,
    pub maximized: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub volume: f64,
    pub sub_scale: f64,
    /// Identificador de libmpv; sin valor, el dispositivo predeterminado del sistema.
    pub audio_device: Option<String>,
    pub window: Option<WindowSize>,
    /// Código de un archivo de `locales/`; sin valor, el idioma del sistema.
    pub language: Option<String>,
    pub auto_update: bool,
    /// Cuándo se comprobó por última vez que no había versiones nuevas, en segundos desde 1970.
    pub update_checked: u64,
    /// Última versión de Nitela que se ha usado.
    pub version: String,
    /// Del más reciente al más antiguo.
    pub history: Vec<Entry>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            volume: 100.0,
            sub_scale: 1.0,
            audio_device: None,
            window: None,
            language: None,
            auto_update: true,
            update_checked: 0,
            version: String::new(),
            history: Vec::new(),
        }
    }
}

/// Dos formas de escribir la misma ruta deben dar la misma clave.
fn key(path: &str) -> String {
    if path.contains("://") {
        return path.to_owned();
    }
    let path =
        std::path::absolute(path).map_or_else(|_| path.to_owned(), |p| p.to_string_lossy().into_owned());
    if cfg!(windows) { path.to_lowercase() } else { path }
}

/// Las direcciones con usuario o contraseña no se guardan en disco.
fn has_credentials(path: &str) -> bool {
    path.split_once("://").is_some_and(|(_, rest)| rest.split(['/', '?', '#']).next().unwrap().contains('@'))
}

impl Settings {
    pub fn entry(&self, path: &str) -> Option<&Entry> {
        let key = self::key(path);
        self.history.iter().find(|e| self::key(&e.path) == key)
    }

    /// Guarda la entrada como la más reciente.
    pub fn record(&mut self, entry: Entry) {
        if entry.path.is_empty() || has_credentials(&entry.path) {
            return;
        }
        self.forget(&entry.path);
        self.history.insert(0, entry);
        self.history.truncate(MAX_HISTORY);
    }

    pub fn forget(&mut self, path: &str) {
        let key = self::key(path);
        self.history.retain(|e| self::key(&e.path) != key);
    }
}

pub struct Store {
    path: Option<PathBuf>,
    pub settings: Settings,
    /// Último contenido escrito, para no tocar el disco sin cambios.
    written: String,
}

/// Carpeta de datos del usuario. `NITELA_DATA` permite usar otra.
pub fn data_dir() -> Option<PathBuf> {
    if let Some(dir) = env::var_os("NITELA_DATA") {
        return Some(dir.into());
    }
    if cfg!(windows) {
        return Some(PathBuf::from(env::var_os("APPDATA")?).join(NAME));
    }
    let config = env::var_os("XDG_CONFIG_HOME").map(PathBuf::from);
    Some(config.or_else(|| Some(PathBuf::from(env::var_os("HOME")?).join(".config")))?.join("nitela"))
}

impl Store {
    /// Sin guardado en disco.
    pub fn in_memory(settings: Settings) -> Self {
        Self { path: None, settings, written: String::new() }
    }

    /// Lee los ajustes. Si el archivo está dañado, lo aparta y empieza de cero.
    pub fn load(dir: Option<PathBuf>) -> Self {
        let Some(path) = dir.map(|d| d.join("settings.json")) else {
            return Self::in_memory(Settings::default());
        };
        let written = fs::read_to_string(&path).unwrap_or_default();
        let settings = serde_json::from_str(&written).unwrap_or_else(|e| {
            if !written.is_empty() {
                eprintln!("Ajustes dañados ({e}): se guarda una copia en settings.bak");
                let _ = fs::rename(&path, path.with_extension("bak"));
            }
            Settings::default()
        });
        Self { path: Some(path), settings, written }
    }

    pub fn save(&mut self) -> io::Result<()> {
        let Some(path) = &self.path else { return Ok(()) };
        let text = serde_json::to_string_pretty(&self.settings)?;
        if text == self.written {
            return Ok(());
        }
        write_atomically(path, &text)?;
        self.written = text;
        Ok(())
    }
}

/// Un corte a mitad de escritura no debe dejar el archivo a medias.
fn write_atomically(path: &Path, text: &str) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    let temp = path.with_extension("tmp");
    fs::write(&temp, text)?;
    fs::rename(&temp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(path: &str, position: f64) -> Entry {
        Entry { path: path.into(), position, ..Entry::default() }
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir = env::temp_dir().join(format!("nitela-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn history_keeps_one_entry_per_file_most_recent_first() {
        let mut s = Settings::default();
        s.record(entry("/v/a.mkv", 1.0));
        s.record(entry("/v/b.mkv", 2.0));
        s.record(entry("/v/x/../a.mkv", 3.0));
        if cfg!(windows) {
            assert_eq!(s.history.len(), 2);
            assert_eq!(s.entry("/V/A.mkv").unwrap().position, 3.0);
        }
        s.record(entry("/v/a.mkv", 4.0));
        assert_eq!(s.history[0].position, 4.0);
        for i in 0..300 {
            s.record(entry(&format!("/v/{i}.mkv"), 0.0));
        }
        assert_eq!(s.history.len(), MAX_HISTORY);
    }

    #[test]
    fn never_stores_credentials() {
        let mut s = Settings::default();
        s.record(entry("https://ana:clave@example.com/v.mp4", 0.0));
        assert!(s.history.is_empty());
        s.record(entry("https://example.com/@canal/v.mp4", 0.0));
        assert_eq!(s.history.len(), 1);
    }

    #[test]
    fn survives_reload_and_damaged_files() {
        let dir = temp_dir("store");
        let mut store = Store::load(Some(dir.clone()));
        assert_eq!(store.settings, Settings::default());
        store.settings.volume = 42.0;
        store.settings.record(entry("/v/a.mkv", 9.0));
        store.save().unwrap();
        assert_eq!(Store::load(Some(dir.clone())).settings, store.settings);

        fs::write(dir.join("settings.json"), "{ roto").unwrap();
        assert_eq!(Store::load(Some(dir.clone())).settings, Settings::default());
        assert_eq!(fs::read_to_string(dir.join("settings.bak")).unwrap(), "{ roto");
        fs::remove_dir_all(dir).unwrap();
    }
}
