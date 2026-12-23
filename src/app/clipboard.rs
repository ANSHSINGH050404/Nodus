//! Standard Windows bitmap clipboard formats missing from GPUI's reader.
use windows_sys::Win32::System::{
    DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard},
    Memory::{GlobalLock, GlobalSize, GlobalUnlock},
    Ole::{CF_DIB, CF_DIBV5},
};

struct Clipboard;
impl Drop for Clipboard {
    fn drop(&mut self) {
        unsafe {
            CloseClipboard();
        }
    }
}

pub(super) fn bitmap_image() -> Option<gpui::Image> {
    // Clipboard access and its global-memory lock remain on this thread. No
    // handle is transferred or freed, and only the encoded bytes leave here.
    if unsafe { OpenClipboard(std::ptr::null_mut()) } == 0 {
        return None;
    }
    let _clipboard = Clipboard;
    for format in [CF_DIB, CF_DIBV5] {
        let handle = unsafe { GetClipboardData(format as u32) };
        if handle.is_null() {
            continue;
        }
        let length = unsafe { GlobalSize(handle) };
        if !(40..=crate::workspace::attachments::MAX_IMAGE_BYTES).contains(&length) {
            continue;
        }
        let pointer = unsafe { GlobalLock(handle) };
        if pointer.is_null() {
            continue;
        }
        let bytes = unsafe { std::slice::from_raw_parts(pointer.cast::<u8>(), length) };
        let bitmap = crate::workspace::attachments::bitmap_file_from_dib(bytes);
        unsafe {
            GlobalUnlock(handle);
        }
        if let Some(bitmap) = bitmap {
            return Some(gpui::Image::from_bytes(gpui::ImageFormat::Bmp, bitmap));
        }
    }
    None
}
