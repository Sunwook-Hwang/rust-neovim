//! Links the unit tests as `crates/rvi/build.rs` links the editor.
fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rustc-link-arg=-Wl,-delay_framework,AppKit");
    }
}
