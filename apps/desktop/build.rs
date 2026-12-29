//! Opt in with an explicit, trusted wasm-bindgen executable. Never download from a build script.
use std::{env, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rustc-check-cfg=cfg(musickit_login)");
    println!("cargo:rerun-if-env-changed=ECHOVAULT_WASM_BINDGEN");
    println!("cargo:rerun-if-changed=../apple-login");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows")
        || env::var_os("CARGO_FEATURE_DESKTOP").is_none()
    {
        return;
    }
    let Some(exe) = env::var_os("ECHOVAULT_WASM_BINDGEN") else {
        return;
    };
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let target = out.join("login");
    let status = Command::new(env::var_os("CARGO").unwrap())
        .env_remove("CARGO_ENCODED_RUSTFLAGS")
        .env("RUSTUP_AUTO_INSTALL", "0")
        .args([
            "build",
            "--frozen",
            "--release",
            "--target",
            "wasm32-unknown-unknown",
            "--manifest-path",
            "../apple-login/Cargo.toml",
            "--target-dir",
        ])
        .arg(&target)
        .status()
        .expect("launch cargo for Rust sign-in");
    assert!(status.success(), "Rust WebAssembly sign-in build failed");
    let status = Command::new(exe)
        .args(["--target", "web", "--no-typescript", "--out-dir"])
        .arg(&out)
        .arg(target.join("wasm32-unknown-unknown/release/echovault_apple_login.wasm"))
        .status()
        .expect("launch wasm-bindgen");
    assert!(status.success(), "generate Rust browser bindings");
    // WebView2 versions without source-phase imports need the web target.
    // Emit the generated module's default initializer call in the binding file.
    let bindings = out.join("echovault_apple_login.js");
    let mut glue = std::fs::read_to_string(&bindings).expect("read generated bindings");
    let init = glue
        .split_once(" as default")
        .expect("wasm-bindgen default initializer")
        .0
        .split_whitespace()
        .last()
        .unwrap()
        .to_owned();
    assert_eq!(init, "__wbg_init");
    glue.push_str(&format!("\n{init}();\n"));
    std::fs::write(bindings, glue).expect("write browser bindings");
    println!("cargo:rustc-cfg=musickit_login");
}
