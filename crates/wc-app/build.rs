//! Embute o ícone no executável.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=resources");

    if std::env::var("CARGO_CFG_TARGET_OS").is_ok_and(|os| os == "windows") {
        embed_resource::compile(
            "resources/app.rc",
            embed_resource::ParamsIncludeDirs(["resources"]),
        )
        // Sem o ícone o build falha, em vez de gerar um executável incompleto.
        .manifest_required()
        .expect("não foi possível embutir o ícone");
    }
}
