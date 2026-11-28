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
    println!("cargo:rerun-if-changed=resources/nodus.ico");

    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    let out_dir = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR is set by Cargo"));
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").expect("manifest dir"));

    embed_windows_resources(&manifest_dir, &out_dir);

    if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("gnu") {
        generate_ktmw32_import_lib(&manifest_dir, &out_dir);
    }
}

fn generate_ktmw32_import_lib(manifest_dir: &Path, out_dir: &Path) {
    let def = manifest_dir.join("resources").join("ktmw32.def");
    let library = out_dir.join("libktmw32.a");

    let needs_generate =
        !library.exists() || std::fs::metadata(&library).map(|m| m.len()).unwrap_or(0) == 0;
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

fn embed_windows_resources(manifest_dir: &Path, out_dir: &Path) {
    let arch = env::var("CARGO_CFG_TARGET_ARCH").ok();
    let Some((machine, reloc_type)) = (match arch.as_deref() {
        Some("x86_64") => Some((0x8664_u16, 0x0003_u16)),
        Some("x86") => Some((0x014c_u16, 0x0007_u16)),
        Some("aarch64") => Some((0xaa64_u16, 0x0002_u16)),
        _ => None,
    }) else {
        println!("cargo:warning=unsupported Windows arch for resource embedding");
        return;
    };

    let xml_path = manifest_dir.join("resources").join("nodus.manifest.xml");
    let manifest_bytes = std::fs::read(&xml_path)
        .unwrap_or_else(|e| panic!("failed to read {}: {e}", xml_path.display()));

    let ico_path = manifest_dir.join("resources").join("nodus.ico");
    let ico_bytes = std::fs::read(&ico_path)
        .unwrap_or_else(|e| panic!("failed to read {}: {e}", ico_path.display()));
    let resources = parse_icon_resources(&ico_bytes, manifest_bytes);
    let coff = build_resources_coff(resources, machine, reloc_type);
    let obj_path = out_dir.join("nodus.resources.o");
    if std::fs::read(&obj_path).ok().as_deref() != Some(coff.as_slice()) {
        std::fs::write(&obj_path, &coff)
            .unwrap_or_else(|e| panic!("failed to write {}: {e}", obj_path.display()));
    }

    println!("cargo:rustc-link-arg={}", obj_path.display());
}

fn parse_icon_resources(ico: &[u8], manifest: Vec<u8>) -> Vec<(u16, u16, Vec<u8>)> {
    assert!(
        ico.len() >= 6 && ico[0..2] == [0, 0] && ico[2..4] == [1, 0],
        "invalid ICO header"
    );
    let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
    assert!(
        count > 0 && ico.len() >= 6 + count * 16,
        "invalid ICO directory"
    );
    let mut resources = vec![(24, 1, manifest)];
    let mut group = Vec::with_capacity(6 + count * 14);
    group.extend_from_slice(&[0, 0, 1, 0]);
    group.extend_from_slice(&(count as u16).to_le_bytes());
    let mut images = Vec::with_capacity(count);
    for index in 0..count {
        let entry = &ico[6 + index * 16..6 + (index + 1) * 16];
        let length = u32::from_le_bytes(entry[8..12].try_into().unwrap()) as usize;
        let offset = u32::from_le_bytes(entry[12..16].try_into().unwrap()) as usize;
        assert!(
            offset
                .checked_add(length)
                .is_some_and(|end| end <= ico.len()),
            "ICO frame outside file"
        );
        group.extend_from_slice(&entry[..12]);
        group.extend_from_slice(&((index + 1) as u16).to_le_bytes());
        images.push((3, (index + 1) as u16, ico[offset..offset + length].to_vec()));
    }
    resources.push((14, 1, group));
    resources.extend(images);
    resources.sort_by_key(|item| (item.0, item.1));
    resources
}

/// Build a COFF `.rsrc` section for the manifest, group icon, and icon frames.
fn build_resources_coff(
    mut resources: Vec<(u16, u16, Vec<u8>)>,
    machine: u16,
    reloc_type: u16,
) -> Vec<u8> {
    const COFF_HEADER_LEN: usize = 20;
    const SECTION_HEADER_LEN: usize = 40;
    const RELOC_LEN: usize = 10;
    resources.sort_by_key(|item| (item.0, item.1));
    let mut tree = vec![0u8; 16];
    let mut types: Vec<u16> = resources.iter().map(|r| r.0).collect();
    types.sort_unstable();
    types.dedup();
    let root_entries = tree.len();
    tree.resize(tree.len() + types.len() * 8, 0);
    put_u16(&mut tree, 14, types.len() as u16);
    for (i, ty) in types.iter().enumerate() {
        put_u32(&mut tree, root_entries + i * 8, *ty as u32);
        let type_dir = tree.len();
        put_u32(
            &mut tree,
            root_entries + i * 8 + 4,
            0x8000_0000 | type_dir as u32,
        );
        let ids: Vec<_> = resources.iter().filter(|r| r.0 == *ty).collect();
        tree.resize(tree.len() + 16 + ids.len() * 8, 0);
        put_u16(&mut tree, type_dir + 14, ids.len() as u16);
        for (j, resource) in ids.iter().enumerate() {
            let id_entry = type_dir + 16 + j * 8;
            put_u32(&mut tree, id_entry, resource.1 as u32);
            let lang_dir = tree.len();
            put_u32(&mut tree, id_entry + 4, 0x8000_0000 | lang_dir as u32);
            tree.resize(tree.len() + 24, 0);
            put_u16(&mut tree, lang_dir + 14, 1);
            put_u32(&mut tree, lang_dir + 16, 0x0409);
        }
    }
    let data_entries_start = tree.len();
    let data_count = resources.len();
    tree.resize(tree.len() + data_count * 16, 0);
    let mut relocation_offsets = Vec::with_capacity(data_count);
    let mut payload = Vec::new();
    let mut data_index = 0;
    for ty in &types {
        let ids: Vec<_> = resources.iter().filter(|r| r.0 == *ty).collect();
        for resource in ids {
            let lang_offset = find_lang_dir_data_entry(&tree, *ty, resource.1);
            let data_entry = data_entries_start + data_index * 16;
            put_u32(&mut tree, lang_offset, data_entry as u32);
            let pad = (8 - (payload.len() % 8)) % 8;
            payload.resize(payload.len() + pad, 0);
            let data_offset = tree.len() + payload.len();
            put_u32(&mut tree, data_entry, data_offset as u32);
            put_u32(&mut tree, data_entry + 4, resource.2.len() as u32);
            payload.extend_from_slice(&resource.2);
            relocation_offsets.push(data_entry as u32);
            data_index += 1;
        }
    }
    let rsrc_size = tree.len() + payload.len();
    let rsrc_offset = (COFF_HEADER_LEN + SECTION_HEADER_LEN) as u32;
    let reloc_offset = rsrc_offset + rsrc_size as u32;
    let symtab_offset = reloc_offset + (RELOC_LEN * data_count) as u32;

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
    buf.extend_from_slice(&(data_count as u16).to_le_bytes()); // NumberOfRelocations
    buf.extend_from_slice(&0_u16.to_le_bytes()); // NumberOfLinenumbers
    buf.extend_from_slice(&0x4030_0040_u32.to_le_bytes()); // INITIALIZED_DATA | ALIGN_4BYTES | MEM_READ

    buf.extend_from_slice(&tree);
    buf.extend_from_slice(&payload);
    for offset in relocation_offsets {
        buf.extend_from_slice(&offset.to_le_bytes());
        buf.extend_from_slice(&0_u32.to_le_bytes());
        buf.extend_from_slice(&reloc_type.to_le_bytes());
    }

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

fn put_u16(buf: &mut [u8], offset: usize, value: u16) {
    buf[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
}

fn put_u32(buf: &mut [u8], offset: usize, value: u32) {
    buf[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

fn find_lang_dir_data_entry(tree: &[u8], ty: u16, id: u16) -> usize {
    let root_count = u16::from_le_bytes([tree[14], tree[15]]) as usize;
    for index in 0..root_count {
        let entry = 16 + index * 8;
        if u32::from_le_bytes(tree[entry..entry + 4].try_into().unwrap()) as u16 != ty {
            continue;
        }
        let type_dir = (u32::from_le_bytes(tree[entry + 4..entry + 8].try_into().unwrap())
            & 0x7fff_ffff) as usize;
        let count = u16::from_le_bytes([tree[type_dir + 14], tree[type_dir + 15]]) as usize;
        for child in 0..count {
            let id_entry = type_dir + 16 + child * 8;
            if u32::from_le_bytes(tree[id_entry..id_entry + 4].try_into().unwrap()) as u16 == id {
                let lang_dir =
                    (u32::from_le_bytes(tree[id_entry + 4..id_entry + 8].try_into().unwrap())
                        & 0x7fff_ffff) as usize;
                return lang_dir + 16 + 4;
            }
        }
    }
    unreachable!("resource directory entry missing")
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
