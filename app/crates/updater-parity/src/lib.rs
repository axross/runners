//! The pinned verifier for the Windows Tauri shell's feed parity tests.

#[cfg(all(windows, feature = "verifier"))]
pub use tauri_plugin_updater as updater;
