mod app;
#[cfg(target_os = "macos")]
mod app_menu;
pub mod commands;
pub mod confirmation;
mod icon;
#[cfg(target_os = "macos")]
mod login_item;
mod screen;
pub mod state;
mod tray;
#[path = "updates/client.rs"]
pub mod update_client;
#[cfg(any(windows, target_os = "macos"))]
mod updates;

pub use app::{HIDDEN_EVENT, MAIN_WINDOW, hide_main_window, on_window_event, opener, run};
