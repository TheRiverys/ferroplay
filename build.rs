//! Copia libmpv-2.dll desde `vendor/` junto al ejecutable compilado.
use std::{env, fs, path::PathBuf};

fn main() {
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
