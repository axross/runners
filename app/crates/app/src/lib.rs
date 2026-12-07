//! Marshal's graphical shell and the session that talks to the agent.

#[cfg(all(feature = "tauri-shell", feature = "gpui-shell"))]
compile_error!(
    "select one Marshal shell; use --no-default-features --features gpui-shell for GPUI"
);
#[cfg(not(any(feature = "tauri-shell", feature = "gpui-shell")))]
compile_error!("select a Marshal shell with tauri-shell or gpui-shell");

mod host;
#[cfg(target_os = "macos")]
mod login_item;

#[cfg(feature = "tauri-shell")]
mod app;
#[cfg(all(feature = "tauri-shell", target_os = "macos"))]
mod app_menu;
#[cfg(feature = "tauri-shell")]
pub mod commands;
#[cfg(feature = "tauri-shell")]
pub mod confirmation;
#[cfg(feature = "tauri-shell")]
mod icon;
#[cfg(feature = "tauri-shell")]
mod screen;
#[cfg(feature = "tauri-shell")]
pub mod state;
#[cfg(feature = "tauri-shell")]
mod tray;
#[cfg(all(feature = "tauri-shell", any(windows, target_os = "macos")))]
mod updates;

#[cfg(feature = "tauri-shell")]
pub use app::{HIDDEN_EVENT, MAIN_WINDOW, hide_main_window, on_window_event, opener, run};
#[cfg(all(feature = "tauri-shell", any(windows, target_os = "macos")))]
#[doc(hidden)]
pub use updates::{Allowed, Downloaded, Feed};

#[cfg(feature = "gpui-shell")]
mod gpui_shell;
#[cfg(all(feature = "gpui-shell", not(feature = "tauri-shell")))]
pub use gpui_shell::run;
