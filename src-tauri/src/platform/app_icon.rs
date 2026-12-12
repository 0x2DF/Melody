//! Each skin's icon on the running window, so on its title bar, taskbar button
//! and Alt+Tab entry. The executable and its shortcuts keep their own.

use melody_core::error::{AppError, Result};
use melody_core::platform::AppIcon;
use melody_core::settings::SKINS;
use tauri::AppHandle;

/// In the order of [`SKINS`].
const ICONS: [&[u8]; SKINS.len()] = [
    include_bytes!("../../icons/skins/classic.png"),
    include_bytes!("../../icons/skins/neon.png"),
    include_bytes!("../../icons/skins/liner.png"),
    include_bytes!("../../icons/skins/concrete.png"),
    include_bytes!("../../icons/skins/phosphor.png"),
    include_bytes!("../../icons/skins/tidepool.png"),
    include_bytes!("../../icons/skins/bubblegum.png"),
    include_bytes!("../../icons/skins/walnut.png"),
    include_bytes!("../../icons/skins/blueprint.png"),
    include_bytes!("../../icons/skins/riso.png"),
    include_bytes!("../../icons/skins/aurora.png"),
    include_bytes!("../../icons/skins/deco.png"),
];

fn icon_of(skin: &str) -> Result<&'static [u8]> {
    SKINS
        .iter()
        .position(|known| *known == skin)
        .map(|index| ICONS[index])
        .ok_or_else(|| AppError::new("SKIN_UNKNOWN", "That skin does not exist."))
}

pub struct WindowIcon {
    #[cfg_attr(not(windows), allow(dead_code))]
    app: AppHandle,
}

impl WindowIcon {
    pub fn new(app: AppHandle) -> Self {
        Self { app }
    }
}

impl AppIcon for WindowIcon {
    fn show(&self, skin: &str) -> Result<()> {
        let png = icon_of(skin)?;
        #[cfg(windows)]
        windows::show(&self.app, png)?;
        #[cfg(not(windows))]
        let _ = png;
        Ok(())
    }
}

#[cfg(windows)]
mod windows {
    //! Tauri sets only the small icon, and the taskbar shows the big one, so
    //! both are sent to the window here.

    use std::collections::HashMap;
    use std::sync::{LazyLock, Mutex, PoisonError};

    use melody_core::error::{AppError, Result};
    use tauri::{AppHandle, Manager};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateIconFromResourceEx, GetSystemMetrics, ICON_BIG, ICON_SMALL, LR_DEFAULTCOLOR,
        SM_CXICON, SM_CXSMICON, SendMessageW, WM_SETICON,
    };

    /// Made once for each image and size, and kept: the window holds them.
    static HANDLES: LazyLock<Mutex<HashMap<(usize, i32), usize>>> = LazyLock::new(Mutex::default);

    fn failed() -> AppError {
        AppError::new("ICON_FAILED", "The app icon could not be changed.")
    }

    fn handle(png: &'static [u8], size: i32) -> Result<usize> {
        let mut handles = HANDLES.lock().unwrap_or_else(PoisonError::into_inner);
        let key = (png.as_ptr() as usize, size);
        if let Some(handle) = handles.get(&key) {
            return Ok(*handle);
        }
        // SAFETY: the pointer and length describe `png`, which is only read.
        let icon = unsafe {
            CreateIconFromResourceEx(
                png.as_ptr(),
                png.len() as u32,
                1,
                0x0003_0000,
                size,
                size,
                LR_DEFAULTCOLOR,
            )
        };
        if icon.is_null() {
            return Err(failed());
        }
        handles.insert(key, icon as usize);
        Ok(icon as usize)
    }

    pub fn show(app: &AppHandle, png: &'static [u8]) -> Result<()> {
        let window = app.get_webview_window("main").ok_or_else(failed)?;
        let hwnd = window.hwnd().map_err(|_| failed())?;
        for (kind, metric) in [(ICON_SMALL, SM_CXSMICON), (ICON_BIG, SM_CXICON)] {
            // SAFETY: reads a system value.
            let size = unsafe { GetSystemMetrics(metric) };
            let icon = handle(png, size)?;
            // SAFETY: a live window of this process, and an icon never destroyed.
            unsafe { SendMessageW(hwnd.0, WM_SETICON, kind as usize, icon as isize) };
        }
        Ok(())
    }

    #[cfg(test)]
    #[test]
    fn windows_takes_every_icon() {
        for png in super::ICONS {
            for size in [16, 32, 48] {
                handle(png, size).unwrap();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_skin_has_its_own_png() {
        for skin in SKINS {
            assert!(icon_of(skin).unwrap().starts_with(b"\x89PNG"), "{skin}");
        }
        let mut distinct = ICONS.to_vec();
        distinct.sort();
        distinct.dedup();
        assert_eq!(distinct.len(), SKINS.len());
        assert!(icon_of("plaid").is_err());
    }
}
