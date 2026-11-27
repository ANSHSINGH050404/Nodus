//! Build-time fix for Windows GNU toolchains.
//!
//! GPUI's Windows backend links `ktmw32` (the Kernel Transaction Manager).
//! Rust's bundled MinGW sysroot does not ship `libktmw32.a`, so the final link
//! fails with `ld: cannot find -lktmw32`. The `rust-lld` binary that ships with
//! the same toolchain can build an import library directly from the committed
//! `.def` file, so the application builds without a machine-specific link path.
//!
//! MSVC and non-Windows targets need nothing here.

use std::env;
use std::path::PathBuf;
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=resources/ktmw32.def");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows")
        || env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("gnu")
    {
        return;
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR is set by Cargo"));
    let manifest = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("manifest dir"));
    let def = manifest.join("resources").join("ktmw32.def");
    let library = out_dir.join("libktmw32.a");

    let needs_generate = !library.exists()\n        || std::fs::metadata(&library).map(|m| m.len()).unwrap_or(0) == 0;\n    if needs_generate {
        let Some(lld) = find_rust_lld() else {
            println!(
                "cargo:warning=rust-lld was not found; if linking fails with -lktmw32, install a toolchain that ships it"
            );
            return;
        };
        let status = Command::new(&lld)
            .arg("-flavor")
            .arg("link")
            .arg("/lib")
            .arg(format!("/def:{}", def.display()))
            .arg(format!("/out:{}", library.display()))
            .arg("/machine:x64")
            .status();
        match status {
            Ok(status) if status.success() && library.exists() => {}
            Ok(status) => {
                println!(
                    "cargo:warning=rust-lld exited with {status} while generating libktmw32.a"
                );
                return;
            }
            Err(error) => {
                println!("cargo:warning=could not run rust-lld: {error}");
                return;
            }
        }
    }

    println!("cargo:rustc-link-search=native={}", out_dir.display());
}

fn find_rust_lld() -> Option<PathBuf> {
    if let Ok(rustc) = env::var("RUSTC")
        && let Ok(output) = Command::new(rustc).args(["--print", "sysroot"]).output()
        && output.status.success()
    {
        let sysroot = PathBuf::from(String::from_utf8_lossy(&output.stdout).trim());
        let candidate = sysroot
            .join("lib")
            .join("rustlib")
            .join(env::var("TARGET").ok()?)
            .join("bin")
            .join("rust-lld.exe");
        if candidate.exists() {
            return Some(candidate);
        }
        // Non-Windows host directories use a different layout.
        let candidate = sysroot.join("lib").join("rustlib").join("rust-lld.exe");
        if candidate.exists() {
            return Some(candidate);
        }
    }
    // Fall back to PATH.
    if Command::new("rust-lld")
        .arg("--version")
        .output()
        .is_ok_and(|output| output.status.success())
    {
        return Some(PathBuf::from("rust-lld"));
    }
    None
}