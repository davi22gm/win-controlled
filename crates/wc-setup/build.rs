//! Embute o ícone e o executável do app, que o instalador grava no disco.
//!
//! O app vem de `WC_PAYLOAD` ou, sem ela, de `target/release/WinControlled.exe`.
//! Se não existir, o build segue com um arquivo vazio e um aviso.
//! Use `scripts/build-setup.ps1` para gerar os dois na ordem certa.

use std::{env, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=resources");
    println!("cargo:rerun-if-env-changed=WC_PAYLOAD");

    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let requested = env::var_os("WC_PAYLOAD")
        .map(PathBuf::from)
        .unwrap_or_else(|| manifest.join("../../target/release/WinControlled.exe"));
    let payload = match requested.canonicalize() {
        Ok(path) => {
            println!("cargo:rerun-if-changed={}", path.display());
            path
        }
        Err(_) => {
            // Um build comum do workspace (testes, clippy) não precisa do app.
            // O instalador gerado assim recusa-se a instalar.
            println!(
                "cargo:warning=app não encontrado em {}; o instalador sairá sem ele.                  Use scripts/build-setup.ps1 para gerar o instalador completo.",
                requested.display()
            );
            println!("cargo:rerun-if-changed={}", requested.display());
            let empty = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR")).join("no-payload.exe");
            std::fs::write(&empty, []).expect("não foi possível criar o arquivo vazio");
            empty
        }
    };
    println!("cargo:rustc-env=WC_PAYLOAD_PATH={}", payload.display());

    if env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "windows") {
        embed_resource::compile(
            "resources/setup.rc",
            embed_resource::ParamsIncludeDirs(["resources"]),
        )
        .manifest_required()
        .expect("não foi possível embutir o ícone");
    }
}
