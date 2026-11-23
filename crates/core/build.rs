//! Embeds Neovim's generated msgpack API metadata, formerly compiled into `api/private/helpers.c`.
//!
//! CMake passes `REOVIM_API_METADATA` (the generated `api_metadata.generated.h`, a
//! `packed_api_metadata[]` byte array). Plain `cargo` runs without it embed no metadata.
use std::{env, fs, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-env-changed=REOVIM_API_METADATA");
    let out = PathBuf::from(env::var_os("OUT_DIR").expect("OUT_DIR")).join("api_metadata.bin");
    let bytes = match env::var_os("REOVIM_API_METADATA") {
        Some(path) => {
            let path = PathBuf::from(path);
            println!("cargo:rerun-if-changed={}", path.display());
            let text = fs::read_to_string(&path).expect("read REOVIM_API_METADATA");
            let start = text
                .find("packed_api_metadata[] = {")
                .expect("packed_api_metadata");
            let body = &text[start..];
            let body = &body[body.find('{').unwrap() + 1..body.find('}').expect("array end")];
            body.split(',')
                .map(str::trim)
                .filter(|item| !item.is_empty())
                .map(|item| item.parse::<u8>().expect("metadata byte"))
                .collect()
        }
        None => Vec::new(),
    };
    fs::write(out, bytes).expect("write api_metadata.bin");
}
