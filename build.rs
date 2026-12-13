//! Copia libmpv-2.dll desde `vendor/` junto al ejecutable e incrusta en este el icono y la versión.
use std::{env, fs, path::PathBuf};

fn main() {
    #[cfg(windows)]
    embed_resources();
    copy_libmpv();
}

/// Icono y datos que Windows muestra en el Explorador y en «Abrir con».
#[cfg(windows)]
fn embed_resources() {
    println!("cargo:rerun-if-changed=assets/icon.ico");
    let mut resource = winresource::WindowsResource::new();
    resource.set_icon("assets/icon.ico").set("FileDescription", "FerroPlay").set("ProductName", "FerroPlay");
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
