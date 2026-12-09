use std::process::ExitCode;
use std::sync::{Arc, Mutex};

use marshal_session::{Children, Log, Processes, Updater};
use marshal_tray::{Look, SIZES, Watch};
use marshal_view::{GlyphColour, IconState};
use tauri::{AppHandle, Emitter, Manager, RunEvent, Runtime, Window, WindowEvent};

use crate::confirmation::CONFIRMATION_WINDOW;
use crate::host::Host;
use crate::screen::Screen;
use crate::state::{AppState, Latest};
use crate::{commands, icon, tray};

pub const MAIN_WINDOW: &str = "main";

/// the event that tells the main window's page it is being hidden, so the page clears
/// a token half typed before nobody can see it.
pub const HIDDEN_EVENT: &str = "marshal:hidden";

/// hides the main window, after telling its page, from every place the app hides it. The
/// window is hidden even when the page could not be told.
pub fn hide_main_window<R: Runtime>(window: &Window<R>) -> tauri::Result<()> {
    let told = window.emit_to(MAIN_WINDOW, HIDDEN_EVENT, ());
    window.hide()?;
    in_dock(window.app_handle(), false);
    if let Some(state) = window.app_handle().try_state::<AppState>() {
        state.handle.window_shown(false);
    }
    told
}

/// on macOS, makes Marshal a regular app, with a Dock icon and its menus, while its main
/// window is open, and a menu bar app with neither once it is hidden; `LSUIElement`
/// starts it as the latter. Nothing elsewhere.
#[allow(unused_variables)]
fn in_dock<R: Runtime>(app: &AppHandle<R>, shown: bool) {
    #[cfg(target_os = "macos")]
    {
        let policy = if shown {
            tauri::ActivationPolicy::Regular
        } else {
            tauri::ActivationPolicy::Accessory
        };
        let _ = app.set_activation_policy(policy);
    }
}

/// tells the session whether the main window can be seen, which is when it holds the
/// `github` subscription; the session ignores a value it already has.
pub fn tell_session_shown<R: Runtime>(app: &AppHandle<R>) {
    if let Some(state) = app.try_state::<AppState>() {
        state.handle.window_shown(main_window_shown(app));
    }
}

/// what the app does with a window's events: closing the main window hides it and leaves
/// the icon, and closing the confirmation window is a No.
pub fn on_window_event<R: Runtime>(window: &Window<R>, event: &WindowEvent) {
    // a minimised window reports a resize, and one shown or restored gains focus or a size
    if window.label() == MAIN_WINDOW
        && matches!(event, WindowEvent::Resized(_) | WindowEvent::Focused(_))
    {
        tell_session_shown(window.app_handle());
    }
    if let WindowEvent::CloseRequested { api, .. } = event {
        match window.label() {
            MAIN_WINDOW => {
                api.prevent_close();
                let _ = hide_main_window(window);
            }
            CONFIRMATION_WINDOW => {
                // closing the window is a No
                let _ = window.app_handle().state::<AppState>().answer();
            }
            _ => {}
        }
    }
}

/// brings the main window forward, showing it when it is hidden.
pub fn show_main_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
        in_dock(app, true);
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
    tell_session_shown(app);
}

/// whether the main window can be seen: visible and not minimised, so a question put to
/// it is seen. A minimised window counts as not shown, and a question goes to a window
/// of its own.
pub fn main_window_shown<R: Runtime>(app: &AppHandle<R>) -> bool {
    app.get_webview_window(MAIN_WINDOW).is_some_and(|window| {
        window.is_visible().unwrap_or(false) && !window.is_minimized().unwrap_or(false)
    })
}

/// Tauri's opener plugin, which the page cannot reach: its link script is off, and no
/// capability grants its commands. only the app's own `open_job` opens a page with it.
/// `open_log_folder` calls the function `open_path` that `tauri-plugin-opener` exports,
/// which does not use the registered plugin.
pub fn opener<R: Runtime>() -> impl tauri::plugin::Plugin<R> {
    tauri_plugin_opener::Builder::new()
        .open_js_links_on_click(false)
        .build()
}

/// where the app updates itself, Windows and the Mac, the feed and a watch on the agent's
/// process, which on the Mac knows the agents this app started; elsewhere neither.
#[cfg(any(windows, target_os = "macos"))]
fn update_seams(
    app: &AppHandle,
    log: &Arc<dyn Log>,
    executable: &std::path::Path,
    children: Arc<Children>,
    in_place: bool,
) -> (Option<Arc<dyn Updater>>, Arc<dyn Processes>) {
    (
        crate::updates::feed(app, Arc::clone(log), executable.to_path_buf(), in_place),
        crate::updates::processes(children),
    )
}

#[cfg(not(any(windows, target_os = "macos")))]
fn update_seams(
    _app: &AppHandle,
    _log: &Arc<dyn Log>,
    _executable: &std::path::Path,
    _children: Arc<Children>,
    _in_place: bool,
) -> (Option<Arc<dyn Updater>>, Arc<dyn Processes>) {
    (None, Arc::new(marshal_session::NoUpdates))
}

/// connects the session to the agent and shows it on the icon and in the window; the
/// app ends when the session does.
fn start(app: &AppHandle) -> Result<(), Box<dyn std::error::Error>> {
    let host = Host::resolve()?;
    let log = Arc::clone(&host.log);
    let at_login = host.at_login;
    let log_folder = host.log_folder();
    let watch = Arc::new(Mutex::new(Watch::new()));
    let latest = Arc::new(Latest::default());
    let screen = Screen::new(
        app.clone(),
        Arc::clone(&watch),
        Arc::clone(&latest),
        Arc::clone(&log),
    );
    let (handle, session) = host.session(Arc::new(screen), |log, exe, children, in_place| {
        update_seams(app, log, exe, children, in_place)
    });
    app.manage(AppState::new(handle, latest, Arc::clone(&log), log_folder));
    // the window starts hidden, and a start from the sign-in item or the login item leaves
    // it so
    if at_login {
        log.info(if cfg!(target_os = "macos") {
            "Marshal started at login, with its icon only."
        } else {
            "Marshal started at sign-in, with its icon only."
        });
        tell_session_shown(app);
        in_dock(app, false);
    } else {
        show_main_window(app);
    }
    #[cfg(target_os = "macos")]
    crate::app_menu::set(app, None)?;
    tray::create(
        app,
        Look {
            state: IconState::NotInControl,
            colour: GlyphColour::White,
            size: SIZES[0],
        },
    )?;
    icon::spawn(app.clone(), watch, Arc::clone(&log));
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        session.await;
        app.exit(0);
    });
    Ok(())
}

/// runs the app until it is quit; closing the main window hides it and leaves the
/// icon.
pub fn run() -> ExitCode {
    let built = tauri::Builder::default()
        // registered first, so a second launch reaches the first before anything else
        .plugin(tauri_plugin_single_instance::init(
            |app, _args, _directory| {
                show_main_window(app);
            },
        ))
        .plugin(opener())
        .setup(|app| start(app.handle()));
    // only the app mode runs this, so only it registers the updater
    #[cfg(any(windows, target_os = "macos"))]
    let built = built.plugin(crate::updates::plugin());
    #[cfg(target_os = "macos")]
    let built = built.on_menu_event(|app, event| crate::app_menu::on_menu_event(app, &event));
    let context = tauri::generate_context!();
    #[cfg(feature = "rehearsal")]
    let context = crate::updates::rehearsal::configured(context);
    let built = built
        .on_window_event(on_window_event)
        .invoke_handler(commands::handler())
        .build(context);
    match built {
        Ok(app) => {
            app.run(|handle, event| {
                #[cfg(not(target_os = "macos"))]
                let _ = handle;
                match event {
                    // only Quit ends the app; an exit request with no code is the last
                    // window closing
                    RunEvent::ExitRequested {
                        api, code: None, ..
                    } => api.prevent_exit(),
                    // opening Marshal again from the Finder or Spotlight while it runs
                    // shows the window, from a task as the icon menu's Open Marshal does
                    #[cfg(target_os = "macos")]
                    RunEvent::Reopen { .. } => {
                        let handle = handle.clone();
                        tauri::async_runtime::spawn(async move { show_main_window(&handle) });
                    }
                    _ => {}
                }
            });
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("error: Marshal cannot start: {error}");
            ExitCode::FAILURE
        }
    }
}
