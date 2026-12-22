//! The blur behind a see-through window (SDS §4.1). The backdrops Windows offers
//! (`set_effects`) take no tint and look solid, so this asks for the older window
//! composition attribute, which blurs what is behind and leaves the tint to the UI.

use melody_core::error::{AppError, Result};
use tauri::WebviewWindow;

#[cfg(windows)]
pub fn set_blur(window: &WebviewWindow, on: bool) -> Result<()> {
    use std::ffi::c_void;

    use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
    use windows_sys::w;

    /// `ACCENT_POLICY`, which Windows does not document.
    #[repr(C)]
    struct AccentPolicy {
        state: u32,
        flags: u32,
        /// The tint, as `0xAABBGGRR`.
        tint: u32,
        animation: u32,
    }

    /// `WINDOWCOMPOSITIONATTRIBDATA`, likewise.
    #[repr(C)]
    struct AttributeData {
        attribute: u32,
        data: *mut c_void,
        size: usize,
    }

    type SetAttribute = unsafe extern "system" fn(*mut c_void, *mut AttributeData) -> i32;

    const WCA_ACCENT_POLICY: u32 = 19;
    const ACCENT_DISABLED: u32 = 0;
    const ACCENT_ENABLE_ACRYLICBLURBEHIND: u32 = 4;

    let failed = || AppError::new("BLUR_FAILED", "The window could not be blurred.");
    let hwnd = window.hwnd().map_err(|_| failed())?;
    // SAFETY: a NUL-terminated name of a library every window process has loaded.
    let user32 = unsafe { GetModuleHandleW(w!("user32.dll")) };
    // SAFETY: a loaded module and a NUL-terminated name.
    let address =
        unsafe { GetProcAddress(user32, c"SetWindowCompositionAttribute".as_ptr().cast()) }
            .ok_or_else(failed)?;
    // SAFETY: the function of that name has had this signature since Windows 10.
    let set_attribute: SetAttribute = unsafe { std::mem::transmute(address) };

    let mut policy = AccentPolicy {
        state: if on {
            ACCENT_ENABLE_ACRYLICBLURBEHIND
        } else {
            ACCENT_DISABLED
        },
        flags: 0,
        // All but no tint of its own. Acrylic does not draw with an alpha of zero.
        tint: 0x0100_0000,
        animation: 0,
    };
    let mut data = AttributeData {
        attribute: WCA_ACCENT_POLICY,
        data: (&raw mut policy).cast(),
        size: size_of::<AccentPolicy>(),
    };
    // SAFETY: a live window of this process, and data that outlives the call.
    if unsafe { set_attribute(hwnd.0, &mut data) } == 0 {
        return Err(failed());
    }
    Ok(())
}

/// Other systems have no blur yet; their window is only see-through.
#[cfg(not(windows))]
pub fn set_blur(_: &WebviewWindow, _: bool) -> Result<()> {
    Ok(())
}
