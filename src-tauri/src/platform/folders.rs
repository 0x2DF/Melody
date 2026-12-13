//! Folders the app depends on, and how it stops when it cannot use them.

use std::path::PathBuf;

/// The folder the app is installed in. Only Windows installs into one the app
/// can keep data in.
pub fn install_dir() -> Option<PathBuf> {
    if !cfg!(windows) {
        return None;
    }
    Some(std::env::current_exe().ok()?.parent()?.to_owned())
}

/// Folders only an administrator should write to. They are named rather than
/// tried, so that running once as administrator puts nothing there.
pub fn protected_dirs() -> Vec<PathBuf> {
    [
        "ProgramFiles",
        "ProgramFiles(x86)",
        "ProgramW6432",
        "SystemRoot",
    ]
    .iter()
    .filter_map(std::env::var_os)
    .map(PathBuf::from)
    .collect()
}

/// Says why Melody cannot start, and ends it.
pub fn fatal(message: &str) -> ! {
    rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Error)
        .set_title("Melody cannot start")
        .set_description(message)
        .show();
    std::process::exit(1)
}
