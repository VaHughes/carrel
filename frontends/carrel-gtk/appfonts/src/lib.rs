//! The one unsafe call the desktop reader needs, kept out of a crate that
//! forbids unsafe code: hand fontconfig a font file for this process only.
//!
//! Pango gained a safe way to do this in 1.56; Ubuntu 24.04 ships 1.52.

use std::{ffi::CString, os::unix::ffi::OsStrExt, path::Path};

/// Make the font at `file` available to this process. Call it before GTK
/// starts, since a font map made earlier does not see it. `false` when
/// fontconfig refuses it; text then falls back to an installed font.
#[must_use]
pub fn add(file: &Path) -> bool {
    let Ok(name) = CString::new(file.as_os_str().as_bytes()) else {
        return false;
    };
    // SAFETY: a null config means the current one, which fontconfig makes on
    // first use, and `name` is a NUL-terminated string that outlives the
    // call; fontconfig copies it.
    unsafe {
        fontconfig_sys::FcConfigAppFontAddFile(std::ptr::null_mut(), name.as_ptr().cast()) != 0
    }
}
