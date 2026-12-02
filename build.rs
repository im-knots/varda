//! Links clang's runtime library on macOS when ONNX Runtime is linked.
//!
//! ONNX Runtime's prebuilt `CoreML` code uses `@available`, which compiles to calls
//! to `__isPlatformVersionAtLeast`. Rust's std defines that symbol, but release
//! builds use LTO, which drops std's copy because no Rust code calls it, and the
//! link fails. `libclang_rt.osx.a` holds the definition clang normally links.

use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let target_os = std::env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let links_ort = std::env::var_os("CARGO_FEATURE_FACE_DETECTION").is_some();
    if target_os == "macos" && links_ort {
        link_clang_runtime();
    }
}

fn link_clang_runtime() {
    let output = Command::new("clang")
        .arg("--print-runtime-dir")
        .output()
        .expect("face-detection on macOS needs clang on PATH to find libclang_rt.osx.a");
    let dir = PathBuf::from(String::from_utf8_lossy(&output.stdout).trim());
    assert!(
        dir.join("libclang_rt.osx.a").is_file(),
        "libclang_rt.osx.a not found in {}",
        dir.display()
    );
    println!("cargo:rustc-link-search=native={}", dir.display());
    // Not bundled into the rlib: the archive is universal, and the final link
    // reads it straight from the toolchain.
    println!("cargo:rustc-link-lib=static:-bundle=clang_rt.osx");
}
