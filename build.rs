//! Compiles the `.slint` user interface files into Rust code at build time.

fn main() {
    slint_build::compile("ui/main.slint").expect("failed to compile the Slint user interface");
}
