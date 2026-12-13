//! Textos de la interfaz en el idioma en uso.
//!
//! build.rs crea una función por cada texto de `locales/es.json`. Los datos que se intercalan en él son
//! sus parámetros, por orden alfabético.

use std::fmt::Display;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

// `LANGUAGES`, con el código y el nombre de cada idioma, y las funciones.
include!(concat!(env!("OUT_DIR"), "/texts.rs"));

static CURRENT: AtomicUsize = AtomicUsize::new(0);

/// Posición en `LANGUAGES` del idioma en uso.
pub fn current() -> usize {
    CURRENT.load(Relaxed)
}

/// Cambia al idioma `chosen` o, sin elección, al primero de los del sistema que esté traducido.
pub fn choose(chosen: Option<&str>) {
    let wanted = chosen.map_or_else(system_languages, |c| vec![c.to_owned()]);
    let codes: Vec<&str> = LANGUAGES.iter().map(|(code, _)| *code).collect();
    CURRENT.store(best(&codes, &wanted), Relaxed);
}

/// Posición en `codes` del idioma más adecuado. Si no hay ninguno, inglés o, en su defecto, el primero.
fn best(codes: &[&str], wanted: &[String]) -> usize {
    let language = |code: &str| code.split('-').next().unwrap_or_default().to_lowercase();
    wanted
        .iter()
        .map(String::as_str)
        .chain(["en"])
        .find_map(|w| {
            let exact = codes.iter().position(|c| c.eq_ignore_ascii_case(w));
            // «es» vale para «es-MX», y «pt-BR» para «pt-PT».
            exact.or_else(|| codes.iter().position(|c| language(c) == language(w)))
        })
        .unwrap_or(0)
}

/// Idiomas en los que el usuario tiene Windows, por orden de preferencia.
#[cfg(windows)]
fn system_languages() -> Vec<String> {
    use windows_sys::Win32::Globalization::{GetUserPreferredUILanguages, MUI_LANGUAGE_NAME};

    let mut buffer = [0u16; 1024];
    let (mut count, mut size) = (0, buffer.len() as u32);
    // SAFETY: `size` es la capacidad de `buffer`, que recibe los códigos separados por ceros.
    let found =
        unsafe { GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, buffer.as_mut_ptr(), &mut size) };
    if found == 0 {
        return Vec::new();
    }
    buffer.split(|&c| c == 0).take(count as usize).map(String::from_utf16_lossy).collect()
}

#[cfg(not(windows))]
fn system_languages() -> Vec<String> {
    let value = ["LC_ALL", "LC_MESSAGES", "LANG"].iter().find_map(|name| std::env::var(name).ok());
    // Por ejemplo, «es_ES.UTF-8».
    value.iter().map(|v| v.split('.').next().unwrap_or_default().replace('_', "-")).collect()
}

/// Número con los decimales indicados y el separador del idioma.
pub fn decimal(value: f64, digits: usize) -> String {
    format!("{value:.digits$}").replace('.', decimal_separator())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_the_closest_language() {
        let best = |codes: &[&str], wanted: &[&str]| {
            super::best(codes, &wanted.iter().map(|w| (*w).to_owned()).collect::<Vec<_>>())
        };
        let codes = ["es", "en", "pt-BR", "pt-PT"];
        assert_eq!(best(&codes, &["es-MX"]), 0);
        assert_eq!(best(&codes, &["pt-pt", "en-US"]), 3);
        assert_eq!(best(&codes, &["pt-AO"]), 2);
        assert_eq!(best(&codes, &["fr-FR", "es-ES"]), 0);
        assert_eq!(best(&codes, &["fr-FR"]), 1);
        assert_eq!(best(&codes, &[]), 1);
        assert_eq!(best(&["es"], &["fr-FR"]), 0);
    }

    #[test]
    fn reads_the_languages_of_the_system() {
        let languages = system_languages();
        assert!(languages.iter().all(|l| !l.is_empty()), "{languages:?}");
        assert!(!cfg!(windows) || !languages.is_empty());
    }
}
