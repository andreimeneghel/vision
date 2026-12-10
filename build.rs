//! Runs before Vision is compiled:
//! - compiles the `.slint` user interface files into Rust code;
//! - puts the Vision icon (`assets/vision.ico`) into `vision.exe`, so File Explorer, the
//!   Start menu and Settings > Apps show it.

fn main() {
    slint_build::compile("ui/main.slint").expect("failed to compile the Slint user interface");

    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        println!("cargo:rerun-if-changed=assets/vision.ico");
        let mut resources = winresource::WindowsResource::new();
        resources.set_icon("assets/vision.ico");
        resources.compile().expect("failed to put the icon into vision.exe");
    }
}
