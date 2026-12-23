//! Bounded attachment imports with atomic, non-overwriting creation.
use crate::notes::NoteId;
use anyhow::{Context, Result, bail};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
};

pub const MAX_IMAGE_BYTES: usize = 32 * 1024 * 1024;

/// Wrap a packed Windows DIB in a BMP header. Clipboard memory remains owned
/// by Windows, so the result is an independent, bounded file representation.
pub fn bitmap_file_from_dib(dib: &[u8]) -> Option<Vec<u8>> {
    if dib.len() < 40 || dib.len().checked_add(14)? > MAX_IMAGE_BYTES {
        return None;
    }
    let u32_at = |offset| {
        Some(u32::from_le_bytes(
            dib.get(offset..offset + 4)?.try_into().ok()?,
        ))
    };
    let header = u32_at(0)? as usize;
    if !matches!(header, 40 | 108 | 124) || dib.len() < header {
        return None;
    }
    let width = i32::from_le_bytes(dib.get(4..8)?.try_into().ok()?);
    let height = i32::from_le_bytes(dib.get(8..12)?.try_into().ok()?);
    let planes = u16::from_le_bytes(dib.get(12..14)?.try_into().ok()?);
    let bits = u16::from_le_bytes(dib.get(14..16)?.try_into().ok()?);
    let compression = u32_at(16)?;
    if width <= 0
        || height == 0
        || planes != 1
        || !matches!(bits, 1 | 4 | 8 | 16 | 24 | 32)
        || !matches!(compression, 0 | 3 | 6)
        || (compression != 0 && !matches!(bits, 16 | 32))
    {
        return None;
    }
    // Color profiles need an additional layout interpretation. Standard bitmap
    // clipboard producers expose a profile-free CF_DIB alongside CF_DIBV5.
    if header == 124 && u32_at(116)? != 0 {
        return None;
    }
    let used = u32_at(32)? as usize;
    let palette = if used != 0 {
        used
    } else if bits <= 8 {
        1usize << bits
    } else {
        0
    };
    if palette > 256 {
        return None;
    }
    let masks = if header == 40 {
        match compression {
            3 => 12,
            6 => 16,
            _ => 0,
        }
    } else {
        0
    };
    let offset = header
        .checked_add(masks)?
        .checked_add(palette.checked_mul(4)?)?;
    let row = (width as u64)
        .checked_mul(bits as u64)?
        .checked_add(31)?
        .checked_div(32)?
        .checked_mul(4)?;
    let pixels = row.checked_mul(height.unsigned_abs() as u64)?;
    if (offset as u64).checked_add(pixels)? > dib.len() as u64 {
        return None;
    }
    let mut bmp = Vec::with_capacity(dib.len() + 14);
    bmp.extend_from_slice(b"BM");
    bmp.extend_from_slice(&((dib.len() + 14) as u32).to_le_bytes());
    bmp.extend_from_slice(&[0; 4]);
    bmp.extend_from_slice(&((offset + 14) as u32).to_le_bytes());
    bmp.extend_from_slice(dib);
    Some(bmp)
}

pub fn is_supported_image(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "tif" | "tiff" | "svg"
            )
        })
}

pub fn import_image(root: &Path, source: &Path) -> Result<PathBuf> {
    if !is_supported_image(source) {
        bail!("Choose a supported image file");
    }
    let metadata = fs::symlink_metadata(source).context("Could not inspect the image")?;
    if !metadata.is_file() || metadata.file_type().is_symlink() {
        bail!("Choose an image file, not a folder or symbolic link");
    }
    if metadata.len() > MAX_IMAGE_BYTES as u64 {
        bail!("Images must be no larger than 32 MiB");
    }
    let mut bytes = Vec::new();
    fs::File::open(source)?
        .take(MAX_IMAGE_BYTES as u64 + 1)
        .read_to_end(&mut bytes)?;
    create_image(
        root,
        source
            .file_name()
            .and_then(|name| name.to_str())
            .context("The image needs a UTF-8 file name")?,
        &bytes,
    )
}

pub fn create_image(root: &Path, name: &str, bytes: &[u8]) -> Result<PathBuf> {
    if bytes.is_empty() || bytes.len() > MAX_IMAGE_BYTES {
        bail!("Images must contain data and be no larger than 32 MiB");
    }
    if !crate::notes::is_safe_file_name(name) || !is_supported_image(Path::new(name)) {
        bail!("Invalid image file name");
    }
    let relative = Path::new("Attachments");
    super::ensure_visible_destination(&relative.join(name))?;
    let folder = super::safe_join(root, relative)?;
    match fs::create_dir(&folder) {
        Ok(()) => {}
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(error) => return Err(error.into()),
    }
    // Recheck containment after creation, including a pre-existing symlink.
    let folder = super::safe_join(root, relative)?;
    if !folder.is_dir() {
        bail!("Attachments is not a folder");
    }
    let destination = super::unique_path(&folder, name);
    let mut temp = tempfile::NamedTempFile::new_in(&folder)?;
    temp.write_all(bytes)?;
    temp.flush()?;
    temp.as_file().sync_all()?;
    temp.persist_noclobber(&destination)
        .map_err(|error| error.error)
        .context("Could not save image")?;
    Ok(destination.strip_prefix(root)?.to_path_buf())
}

pub fn markdown_embed(note: &NoteId, attachment: &Path) -> String {
    let depth = note
        .parent()
        .map_or(0, |parent| parent.components().count());
    let relative = attachment.to_string_lossy().replace('\\', "/");
    let encoded: String = relative
        .bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() || b"/-_.~".contains(&byte) {
                (byte as char).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect();
    format!("![Image]({}{encoded})", "../".repeat(depth))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bitmap_clipboards_preserve_pixels_and_reject_truncated_or_overflowing_layouts() {
        let mut dib = vec![0u8; 44];
        dib[0..4].copy_from_slice(&40u32.to_le_bytes());
        dib[4..8].copy_from_slice(&1i32.to_le_bytes());
        dib[8..12].copy_from_slice(&(-1i32).to_le_bytes());
        dib[12..14].copy_from_slice(&1u16.to_le_bytes());
        dib[14..16].copy_from_slice(&24u16.to_le_bytes());
        dib[40..44].copy_from_slice(&[20, 30, 40, 0]);
        let bmp = bitmap_file_from_dib(&dib).unwrap();
        assert_eq!(
            &bmp[..14],
            &[b'B', b'M', 58, 0, 0, 0, 0, 0, 0, 0, 54, 0, 0, 0]
        );
        assert_eq!(&bmp[14..], dib.as_slice());
        assert!(bitmap_file_from_dib(&dib[..43]).is_none());
        dib[4..8].copy_from_slice(&i32::MAX.to_le_bytes());
        assert!(bitmap_file_from_dib(&dib).is_none());
    }

    #[test]
    fn images_never_replace_an_existing_attachment_and_links_are_relative() {
        let workspace = tempfile::tempdir().unwrap();
        let a = create_image(workspace.path(), "café (1).png", b"first image").unwrap();
        let b = create_image(workspace.path(), "café (1).png", b"second image").unwrap();
        assert_ne!(a, b);
        assert_eq!(
            fs::read(workspace.path().join(a.clone())).unwrap(),
            b"first image"
        );
        assert_eq!(
            markdown_embed(&NoteId::parse("Projects/2026/Plan.md").unwrap(), &a),
            "![Image](../../Attachments/caf%C3%A9%20%281%29.png)"
        );
        assert!(create_image(workspace.path(), "../outside.png", b"image").is_err());
        assert!(create_image(workspace.path(), "empty.png", b"").is_err());
    }
}
