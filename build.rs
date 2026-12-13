//! Genera los textos de la interfaz, copia libmpv-2.dll desde `vendor/` junto al ejecutable e incrusta
//! en este el icono y la versión.
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::{env, fs};

/// Idioma en el que se escriben primero los textos. Los que falten en otro se muestran en este.
const BASE: &str = "es";

fn main() {
    generate_texts();
    #[cfg(windows)]
    embed_resources();
    copy_libmpv();
}

type Texts = BTreeMap<String, String>;

/// Un archivo de `locales/`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Locale {
    /// El del archivo, como «es» o «pt-BR».
    #[serde(skip)]
    code: String,
    /// Nombre del idioma en ese mismo idioma.
    name: String,
    /// Archivo con los textos propios de Inno Setup. Lo usa scripts/make-installer.ps1.
    #[serde(rename = "inno_setup")]
    _inno_setup: String,
    app: Texts,
    /// También los usa scripts/make-installer.ps1; aquí solo se comprueban.
    installer: Texts,
}

impl Locale {
    fn read(path: &Path) -> Self {
        let text = fs::read_to_string(path).unwrap();
        let locale: Self = serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        Self { code: path.file_stem().unwrap().to_string_lossy().into_owned(), ..locale }
    }

    /// Un texto desconocido o con otros datos es un error; si falta, basta con avisar.
    fn check(&self, base: &Self) {
        let code = &self.code;
        for (texts, originals) in [(&self.app, &base.app), (&self.installer, &base.installer)] {
            for (key, text) in texts {
                let Some(original) = originals.get(key) else {
                    panic!("locales/{code}.json: «{key}» no existe en {BASE}.json");
                };
                let (found, expected) = (placeholders(text), placeholders(original));
                assert!(
                    found == expected,
                    "locales/{code}.json: «{key}» debe llevar {expected:?} y lleva {found:?}"
                );
            }
            let missing: Vec<&str> =
                originals.keys().filter(|k| !texts.contains_key(*k)).map(String::as_str).collect();
            if !missing.is_empty() {
                println!("cargo:warning=locales/{code}.json: faltan {}", missing.join(", "));
            }
        }
    }
}

/// Datos que se intercalan en un texto: `{title}`, `{time}`…
fn placeholders(text: &str) -> BTreeSet<&str> {
    let end = |rest: &'_ str| rest.find('}').unwrap_or_else(|| panic!("llave sin cerrar en «{text}»"));
    text.split('{').skip(1).map(|rest| &rest[..end(rest)]).collect()
}

/// Convierte cada texto en una función. Así el compilador comprueba que existe y que recibe sus
/// datos, y el programa no tiene que leer ni buscar nada mientras se ejecuta.
fn generate_texts() {
    println!("cargo:rerun-if-changed=locales");
    let files = fs::read_dir("locales").unwrap().map(|f| f.unwrap().path());
    let mut locales: Vec<Locale> =
        files.filter(|f| f.extension().is_some_and(|e| e == "json")).map(|f| Locale::read(&f)).collect();
    locales.sort_by_key(|l| (l.code != BASE, l.code.clone()));
    let (base, others) = locales.split_first().unwrap();
    assert!(base.code == BASE, "falta locales/{BASE}.json");
    others.iter().for_each(|l| l.check(base));

    let list: Vec<_> = locales.iter().map(|l| (&l.code, &l.name)).collect();
    let mut code = format!("pub const LANGUAGES: &[(&str, &str)] = &{list:?};\n");
    for (key, text) in &base.app {
        let names = placeholders(text);
        let plain = names.is_empty();
        let value = |t: &str| if plain { format!("{t:?}") } else { format!("format!({t:?})") };
        let parameters: String = names.iter().map(|n| format!("{n}: impl Display, ")).collect();
        let result = if plain { "&'static str" } else { "String" };
        writeln!(code, "#[doc = {text:?}]\npub fn {key}({parameters}) -> {result} {{").unwrap();
        for (i, locale) in (1..).zip(others) {
            if let Some(text) = locale.app.get(key) {
                writeln!(code, "    if current() == {i} {{ return {}; }}", value(text)).unwrap();
            }
        }
        writeln!(code, "    {}\n}}", value(text)).unwrap();
    }
    fs::write(PathBuf::from(env::var("OUT_DIR").unwrap()).join("texts.rs"), code).unwrap();
}

/// Icono y datos que Windows muestra en el Explorador y en «Abrir con».
#[cfg(windows)]
fn embed_resources() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    let mut resource = winresource::WindowsResource::new();
    resource.set_icon("assets/icon.ico").set("FileDescription", "Nitela").set("ProductName", "Nitela");
    if let Err(e) = resource.compile() {
        println!("cargo:warning=El ejecutable se compila sin icono: {e}");
    }
}

fn copy_libmpv() {
    println!("cargo:rerun-if-changed=vendor/libmpv-2.dll");
    let dll = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap()).join("vendor/libmpv-2.dll");
    if !dll.exists() {
        println!("cargo:warning=Falta vendor/libmpv-2.dll. Ejecuta scripts/get-libmpv.ps1");
        return;
    }
    // OUT_DIR está dentro de target/<perfil>/build/; la profundidad depende de la versión de Cargo.
    let out = PathBuf::from(env::var("OUT_DIR").unwrap());
    let build_dir = out.ancestors().find(|p| p.ends_with("build")).unwrap();
    let profile_dir = build_dir.parent().unwrap();
    if let Err(e) = fs::copy(&dll, profile_dir.join("libmpv-2.dll")) {
        println!("cargo:warning=No se pudo copiar libmpv-2.dll: {e}");
    }
}
