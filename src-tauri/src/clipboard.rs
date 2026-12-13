#[cfg(windows)]
pub fn read_text() -> Option<String> {
    use windows::Win32::Foundation::HGLOBAL;
    use windows::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard};
    use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
    const CF_UNICODETEXT: u32 = 13;

    unsafe {
        OpenClipboard(None).ok()?;
        let text = GetClipboardData(CF_UNICODETEXT).ok().and_then(|handle| {
            let data = HGLOBAL(handle.0);
            let start = GlobalLock(data) as *const u16;
            if start.is_null() {
                return None;
            }
            let units = std::slice::from_raw_parts(start, GlobalSize(data) / 2);
            let end = units.iter().position(|&unit| unit == 0).unwrap_or(units.len());
            let text = String::from_utf16_lossy(&units[..end]);
            let _ = GlobalUnlock(data);
            Some(text)
        });
        let _ = CloseClipboard();
        text
    }
}

#[cfg(not(windows))]
pub fn read_text() -> Option<String> {
    None
}
