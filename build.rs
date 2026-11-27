//! Build-time fixes for Windows toolchains.
//!
//! 1. On Windows GNU toolchains, GPUI's backend links `ktmw32` (the Kernel
//!    Transaction Manager). Rust's bundled MinGW sysroot does not ship
//!    `libktmw32.a`, so the final link fails with `ld: cannot find -lktmw32`.
//!    `rust-lld` builds the import library from `resources/ktmw32.def` so no
//!    external MinGW sysroot is required.
//! 2. On all Windows targets, Nodus disables GPUI's `windows-manifest` feature
//!    (which shells out to `windres` and breaks on paths with spaces), yet
//!    GPUI imports `TaskDialogIndirect` from `comctl32.dll` v6. We emit a
//!    minimal COFF `.rsrc` object containing `resources/nodus.manifest.xml`
//!    directly in pure Rust and link it into binaries and test harnesses.
//!
//! Non-Windows targets need nothing here.

use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

fn main() {
    println!("cargo:rerun-if-changed=resources/ktmw32.def");
    println!("cargo:rerun-if-changed=resources/nodus.manifest.xml");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR is set by Cargo"));
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("manifest dir"));

    embed_windows_manifest(&manifest_dir, &out_dir);

    if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("gnu") {
        generate_ktmw32_import_lib(&manifest_dir, &out_dir);
    }
}

fn generate_ktmw32_import_lib(manifest_dir: &Path, out_dir: &Path) {
    let def = manifest_dir.join("resources").join("ktmw32.def");
    let library = out_dir.join("libktmw32.a");

    let needs_generate = !library.exists()
        || std::fs::metadata(&library).map(|m| m.len()).unwrap_or(0) == 0;
    if needs_generate {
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

fn embed_windows_manifest(manifest_dir: &Path, out_dir: &Path) {
    let arch = env::var("CARGO_CFG_TARGET_ARCH").ok();
    let Some((machine, reloc_type)) = (match arch.as_deref() {
        Some("x86_64") => Some((0x8664_u16, 0x0003_u16)),
        Some("x86") => Some((0x014c_u16, 0x0007_u16)),
        Some("aarch64") => Some((0xaa64_u16, 0x0002_u16)),
        _ => None,
    }) else {
        println!("cargo:warning=unsupported Windows arch for manifest embedding");
        return;
    };

    let xml_path = manifest_dir.join("resources").join("nodus.manifest.xml");
    let manifest_bytes = std::fs::read(&xml_path)
        .unwrap_or_else(|e| panic!("failed to read {}: {e}", xml_path.display()));

    let coff = build_manifest_coff(&manifest_bytes, machine, reloc_type);
    let obj_path = out_dir.join("nodus.manifest.o");
    if std::fs::read(&obj_path).ok().as_deref() != Some(coff.as_slice()) {
        std::fs::write(&obj_path, &coff)
            .unwrap_or_else(|e| panic!("failed to write {}: {e}", obj_path.display()));
    }

    println!("cargo:rustc-link-arg={}", obj_path.display());
}

/// Build a minimal Windows COFF object containing a single `.rsrc` section with
/// `RT_MANIFEST` (type 24), resource ID 1, language 0x0409 (en-US).
fn build_manifest_coff(manifest: &[u8], machine: u16, reloc_type: u16) -> Vec<u8> {
    const COFF_HEADER_LEN: usize = 20;
    const SECTION_HEADER_LEN: usize = 40;
    const RSRC_TREE_LEN: usize = 0x58;
    const RELOC_LEN: usize = 10;

    let padded_manifest_len = (manifest.len() + 7) & !7;
    let rsrc_size = RSRC_TREE_LEN + padded_manifest_len;
    let rsrc_offset = (COFF_HEADER_LEN + SECTION_HEADER_LEN) as u32;
    let reloc_offset = rsrc_offset + rsrc_size as u32;
    let symtab_offset = reloc_offset + RELOC_LEN as u32;

    let mut buf = Vec::with_capacity(symtab_offset as usize + 18 + 4);

    // IMAGE_FILE_HEADER
    buf.extend_from_slice(&machine.to_le_bytes());
    buf.extend_from_slice(&1_u16.to_le_bytes()); // NumberOfSections
    buf.extend_from_slice(&0_u32.to_le_bytes()); // TimeDateStamp
    buf.extend_from_slice(&symtab_offset.to_le_bytes());
    buf.extend_from_slice(&1_u32.to_le_bytes()); // NumberOfSymbols
    buf.extend_from_slice(&0_u16.to_le_bytes()); // SizeOfOptionalHeader
    buf.extend_from_slice(&0x0004_u16.to_le_bytes()); // IMAGE_FILE_LINE_NUMS_STRIPPED

    // IMAGE_SECTION_HEADER (.rsrc)
    buf.extend_from_slice(b".rsrc\0\0\0");
    buf.extend_from_slice(&0_u32.to_le_bytes()); // VirtualSize
    buf.extend_from_slice(&0_u32.to_le_bytes()); // VirtualAddress
    buf.extend_from_slice(&(rsrc_size as u32).to_le_bytes());
    buf.extend_from_slice(&rsrc_offset.to_le_bytes());
    buf.extend_from_slice(&reloc_offset.to_le_bytes());
    buf.extend_from_slice(&0_u32.to_le_bytes()); // PointerToLinenumbers
    buf.extend_from_slice(&1_u16.to_le_bytes()); // NumberOfRelocations
    buf.extend_from_slice(&0_u16.to_le_bytes()); // NumberOfLinenumbers
    buf.extend_from_slice(&0x4030_0040_u32.to_le_bytes()); // INITIALIZED_DATA | ALIGN_4BYTES | MEM_READ

    // Root directory (1 ID entry: RT_MANIFEST = 24 -> subdir at 0x18)
    push_resource_dir(&mut buf, 1);
    push_resource_entry(&mut buf, 24, 0x8000_0018);

    // Type directory (1 ID entry: ID = 1 -> subdir at 0x30)
    push_resource_dir(&mut buf, 1);
    push_resource_entry(&mut buf, 1, 0x8000_0030);

    // Language directory (1 ID entry: en-US = 0x0409 -> data entry at 0x48)
    push_resource_dir(&mut buf, 1);
    push_resource_entry(&mut buf, 0x0409, 0x0000_0048);

    // IMAGE_RESOURCE_DATA_ENTRY (OffsetToData is relocated via ADDR32NB)
    buf.extend_from_slice(&(RSRC_TREE_LEN as u32).to_le_bytes());
    buf.extend_from_slice(&(manifest.len() as u32).to_le_bytes());
    buf.extend_from_slice(&0_u32.to_le_bytes()); // CodePage
    buf.extend_from_slice(&0_u32.to_le_bytes()); // Reserved

    // Manifest payload, padded to 8 bytes
    buf.extend_from_slice(manifest);
    buf.resize(buf.len() + (padded_manifest_len - manifest.len()), 0);

    // IMAGE_RELOCATION for OffsetToData at .rsrc + 0x48
    buf.extend_from_slice(&0x0000_0048_u32.to_le_bytes());
    buf.extend_from_slice(&0_u32.to_le_bytes()); // SymbolTableIndex (.rsrc)
    buf.extend_from_slice(&reloc_type.to_le_bytes());

    // IMAGE_SYMBOL for .rsrc
    buf.extend_from_slice(b".rsrc\0\0\0");
    buf.extend_from_slice(&0_u32.to_le_bytes()); // Value
    buf.extend_from_slice(&1_i16.to_le_bytes()); // SectionNumber (1-based)
    buf.extend_from_slice(&0_u16.to_le_bytes()); // Type
    buf.push(3); // IMAGE_SYM_CLASS_STATIC
    buf.push(0); // NumberOfAuxSymbols

    // Empty COFF string table (4-byte length = 4)
    buf.extend_from_slice(&4_u32.to_le_bytes());

    buf
}

fn push_resource_dir(buf: &mut Vec<u8>, id_entries: u16) {
    buf.extend_from_slice(&[0; 14]); // Characteristics, TimeDateStamp, Version, NumberOfNamedEntries
    buf.extend_from_slice(&id_entries.to_le_bytes());
}

fn push_resource_entry(buf: &mut Vec<u8>, id: u32, offset: u32) {
    buf.extend_from_slice(&id.to_le_bytes());
    buf.extend_from_slice(&offset.to_le_bytes());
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