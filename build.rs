fn main() {
    // O manifesto pede os controles atuais do Windows e a nitidez certa em telas com escala.
    println!("cargo:rerun-if-changed=app.manifest");
    println!("cargo:rerun-if-env-changed=AIBAR_TEST_API");
    println!("cargo:rerun-if-env-changed=AIBAR_TEST_DOWNLOADS");
    let dir = std::env::var("CARGO_MANIFEST_DIR").unwrap();
    println!("cargo:rustc-link-arg-bins=/MANIFEST:EMBED");
    println!("cargo:rustc-link-arg-bins=/MANIFESTINPUT:{dir}\\app.manifest");
    // Ícone do AiBar.exe.
    println!("cargo:rerun-if-changed=Assets/AiBar.ico");
    winresource::WindowsResource::new().set_icon("Assets/AiBar.ico").compile().expect("não foi possível incluir o ícone");
}
