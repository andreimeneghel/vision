//! Runs before Vision is compiled:
//! - compiles the `.slint` user interface files into Rust code, with the translations in
//!   `lang/` (see `src/language.rs`);
//! - puts the Vision icon (`assets/vision.ico`) into `vision.exe`, so File Explorer, the
//!   Start menu and Settings > Apps show it.

fn main() {
    let config = slint_build::CompilerConfiguration::new()
        .with_bundled_translations("lang")
        // A text has the same translation everywhere it appears, so the .po files list each once.
        .with_default_translation_context(slint_build::DefaultTranslationContext::None);
    slint_build::compile_with_config("ui/main.slint", config).expect("failed to compile the Slint user interface");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rerun-if-changed=assets/vision.ico");
        let mut resources = winresource::WindowsResource::new();
        resources.set_icon("assets/vision.ico");
        resources.compile().expect("failed to put the icon into vision.exe");
    }
}
