//! Busca, descarga y comprueba las versiones nuevas que se publican en GitHub.

use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use std::{env, process};
use ureq::Agent;
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

pub const CURRENT: &str = env!("CARGO_PKG_VERSION");
const CHECK_EVERY: u64 = 24 * 60 * 60;
const MAX_REPLY: u64 = 1 << 20;
const MAX_INSTALLER: u64 = 500 << 20;

/// De dónde salen las versiones.
pub struct Source {
    /// Descripción en JSON de la última versión publicada.
    pub latest: String,
    /// Los instaladores solo se aceptan si su dirección empieza así.
    pub downloads: String,
}

impl Source {
    pub fn github() -> Self {
        let repo = "TheRiverys/ferroplay";
        Self {
            latest: format!("https://api.github.com/repos/{repo}/releases/latest"),
            downloads: format!("https://github.com/{repo}/releases/download/"),
        }
    }
}

/// Instalador descargado y comprobado.
#[derive(Clone, Debug, PartialEq)]
pub struct Update {
    pub version: String,
    pub installer: PathBuf,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Idle,
    Checking,
    /// No hay ninguna versión más nueva.
    Current,
    /// Versión y porcentaje descargado.
    Downloading(String, u64),
    Ready(Update),
    Failed(String),
}

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    assets: Vec<Asset>,
}

#[derive(Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    /// `sha256:…`, calculado por GitHub al recibir el archivo.
    digest: Option<String>,
}

fn parse_version(text: &str) -> Option<[u32; 3]> {
    let mut parts = text.strip_prefix('v').unwrap_or(text).split('.').map(|n| n.parse().ok());
    let version = [parts.next()??, parts.next()??, parts.next()??];
    parts.next().is_none().then_some(version)
}

/// Solo la copia instalada se actualiza: a su lado está el desinstalador.
pub fn installed() -> bool {
    env::current_exe().is_ok_and(|exe| exe.with_file_name("unins000.exe").exists())
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

/// Indica si toca volver a buscar, también si el reloj del equipo ha retrocedido.
pub fn is_due(checked: u64, now: u64) -> bool {
    !(checked..checked.saturating_add(CHECK_EVERY)).contains(&now)
}

/// Carpeta de los instaladores descargados.
pub fn download_dir() -> PathBuf {
    env::temp_dir().join("FerroPlay-actualizacion")
}

/// Busca una versión más nueva que `current` y la deja descargada en `dir`.
pub fn run(source: &Source, current: &str, dir: &Path, mut report: impl FnMut(Status)) {
    report(Status::Checking);
    let result = fetch(source, current, dir, &mut report);
    report(match result {
        Ok(Some(update)) => Status::Ready(update),
        Ok(None) => Status::Current,
        Err(e) => Status::Failed(format!("No se pudo actualizar FerroPlay: {e}")),
    });
}

fn fetch(
    source: &Source,
    current: &str,
    dir: &Path,
    report: &mut impl FnMut(Status),
) -> Result<Option<Update>, String> {
    let agent = agent(source);
    let reply = agent
        .get(&source.latest)
        .header("Accept", "application/vnd.github+json")
        .call()
        .and_then(|mut r| r.body_mut().with_config().limit(MAX_REPLY).read_to_string())
        .map_err(|e| e.to_string())?;
    let release: Release = serde_json::from_str(&reply).map_err(|e| e.to_string())?;
    let newest = parse_version(&release.tag_name)
        .ok_or_else(|| format!("la versión «{}» no es válida", release.tag_name))?;
    if Some(newest) <= parse_version(current) {
        let _ = fs::remove_dir_all(dir);
        return Ok(None);
    }

    let version = newest.map(|n| n.to_string()).join(".");
    let name = format!("FerroPlay-{version}-instalador.exe");
    let asset = release.assets.iter().find(|a| a.name == name).ok_or("falta el instalador")?;
    let hash = asset.digest.as_deref().and_then(|d| d.strip_prefix("sha256:"));
    let hash = hash.ok_or("falta la huella del instalador")?;
    if !asset.browser_download_url.starts_with(&source.downloads) {
        return Err("la dirección del instalador no es la esperada".into());
    }
    let installer = dir.join(&name);
    // Puede estar ya descargado si la vez anterior no llegó a instalarse.
    let ready = File::open(&installer).and_then(|mut f| copy(&mut f, &mut io::sink(), |_| {}));
    if !ready.is_ok_and(|h| h.eq_ignore_ascii_case(hash)) {
        download(&agent, &asset.browser_download_url, hash, &installer, |percent| {
            report(Status::Downloading(version.clone(), percent));
        })?;
    }
    Ok(Some(Update { version, installer }))
}

/// Usa los certificados y el proxy de Windows.
fn agent(source: &Source) -> Agent {
    let tls =
        TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build();
    Agent::config_builder()
        .https_only(source.latest.starts_with("https://"))
        .user_agent("FerroPlay")
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_recv_response(Some(Duration::from_secs(30)))
        .tls_config(tls)
        .build()
        .into()
}

fn download(
    agent: &Agent,
    url: &str,
    hash: &str,
    target: &Path,
    mut progress: impl FnMut(u64),
) -> Result<(), String> {
    let mut reply = agent.get(url).call().map_err(|e| e.to_string())?;
    let total = reply.body().content_length().unwrap_or(0);
    let temp = target.with_extension(format!("{}.part", process::id()));
    let mut last = None;
    let result = (|| {
        fs::create_dir_all(target.parent().unwrap_or(Path::new(".")))?;
        let mut file = File::create(&temp)?;
        let mut body = reply.body_mut().with_config().limit(MAX_INSTALLER).reader();
        copy(&mut body, &mut file, |done| {
            let percent = (done * 100).checked_div(total).unwrap_or(0).min(100);
            if last.replace(percent) != Some(percent) {
                progress(percent);
            }
        })
    })();
    let result = match result {
        Ok(h) if h.eq_ignore_ascii_case(hash) => fs::rename(&temp, target).map_err(|e| e.to_string()),
        Ok(_) => Err("la descarga no coincide con la publicada".into()),
        Err(e) => Err(e.to_string()),
    };
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

/// Copia `from` en `to` y devuelve su SHA-256 en hexadecimal.
fn copy(from: &mut impl Read, to: &mut impl Write, mut progress: impl FnMut(u64)) -> io::Result<String> {
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; 128 * 1024];
    let mut done = 0;
    loop {
        let n = from.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
        to.write_all(&buffer[..n])?;
        done += n as u64;
        progress(done);
    }
    to.flush()?;
    Ok(hasher.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// Lanza el instalador, que espera a que se cierre FerroPlay. Hay que salir a continuación.
pub fn install(update: &Update, reopen: bool) -> io::Result<()> {
    let mut command = Command::new(&update.installer);
    command.args(["/ACTUALIZAR", "/SUPPRESSMSGBOXES", "/NORESTART", "/NOCLOSEAPPLICATIONS"]);
    if reopen {
        command.arg("/SILENT").arg(format!("/REABRIR={}", env::current_exe()?.display()));
    } else {
        command.arg("/VERYSILENT");
    }
    command.current_dir(env::temp_dir()).spawn().map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_versions_as_numbers() {
        assert!(parse_version("v0.10.0") > parse_version("0.9.12"));
        assert_eq!(parse_version("v1.2.3"), Some([1, 2, 3]));
        for bad in ["", "v1.2", "1.2.3.4", "1.2.3-beta", "../1.2.3"] {
            assert_eq!(parse_version(bad), None, "{bad}");
        }
    }

    #[test]
    fn checks_once_a_day() {
        let now = 1_800_000_000;
        assert!(is_due(0, now));
        assert!(!is_due(now - 60, now));
        assert!(is_due(now - CHECK_EVERY, now));
        assert!(is_due(now + 60, now));
    }
}
