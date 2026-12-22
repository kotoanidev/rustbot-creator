//! What Windows's own console programs say, which is not in UTF-8.

// std reads no code pages (C-079).
#![allow(unsafe_code)]

use std::ptr;

use windows_sys::Win32::Globalization::{CP_OEMCP, MultiByteToWideChar};

/// `bytes` from a program such as `schtasks`, which writes in the system's console code
/// page: "nie można odnaleźć" is in 852 in Poland.
pub(crate) fn text(bytes: &[u8]) -> String {
    let Ok(length) = i32::try_from(bytes.len()) else {
        return String::from_utf8_lossy(bytes).into_owned();
    };
    // SAFETY: `bytes` is valid for `length` bytes. A null buffer of no size asks only for
    // the size that is needed.
    let needed =
        unsafe { MultiByteToWideChar(CP_OEMCP, 0, bytes.as_ptr(), length, ptr::null_mut(), 0) };
    let mut wide = vec![0_u16; usize::try_from(needed).unwrap_or(0)];
    // SAFETY: as above, and `wide` has room for the `needed` characters.
    let written = unsafe {
        MultiByteToWideChar(
            CP_OEMCP,
            0,
            bytes.as_ptr(),
            length,
            wide.as_mut_ptr(),
            needed,
        )
    };
    wide.truncate(usize::try_from(written).unwrap_or(0));
    if wide.is_empty() {
        return String::from_utf8_lossy(bytes).into_owned();
    }
    String::from_utf16_lossy(&wide)
}

#[cfg(test)]
mod tests {
    /// The console's own `chcp` page differs from PC to PC, but each has ASCII.
    #[test]
    fn console_text_is_read() {
        assert_eq!(super::text(b"ERROR: no task"), "ERROR: no task");
        assert_eq!(super::text(b""), "");
        // Every byte is some character in a console page, or a replacement.
        assert_eq!(super::text(b"\xbe.").chars().last(), Some('.'));
    }
}
