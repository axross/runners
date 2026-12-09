//! the commands the web view calls. Each is granted to a window by a capability, so a
//! window calls only the ones its capability names.

use std::fmt::Display;
use std::io;
use std::path::Path;

use marshal_cli::agent::config::Problem;
use marshal_session::{Act, ConfigAnswer, ConfigRequest, Failure, Forms, Shown, Then};
use marshal_view::Confirmation;
use tauri::ipc::Invoke;
use tauri::{AppHandle, Runtime, State, Window};
use tauri_plugin_opener::OpenerExt;

use crate::app::hide_main_window;
use crate::confirmation;
use crate::state::AppState;

/// the view now. `forms` says which token forms the page has open, which only the page
/// knows; the view then shows their state.
#[tauri::command]
pub async fn read_view(state: State<'_, AppState>, forms: Option<Forms>) -> Result<Shown, String> {
    state.handle.read_view(forms).await
}

/// a configuration refusal retains its field locations rather than flattening them
/// into a command's error string. No response contains the file's source text.
#[derive(serde::Serialize)]
pub struct ConfigurationFailure {
    code: String,
    message: String,
    problems: Vec<Problem>,
}

/// `problem` with every token-shaped word of its path and message replaced, as the
/// footer words the same problems.
fn plain_problem(mut problem: Problem) -> Problem {
    problem.path = problem.path.map(|path| marshal_view::plain(&path));
    problem.message = marshal_view::plain(&problem.message);
    problem
}

/// retains structured refusals so the page can label fields and retry store removal
/// independently of the configuration that was saved.
#[tauri::command]
pub async fn configuration(
    state: State<'_, AppState>,
    request: ConfigRequest,
) -> Result<ConfigAnswer, ConfigurationFailure> {
    state
        .handle
        .config(request)
        .await
        .map(|answer| match answer {
            ConfigAnswer::Read(mut read) => {
                read.problems = read.problems.into_iter().map(plain_problem).collect();
                ConfigAnswer::Read(read)
            }
            other => other,
        })
        .map_err(|failure| match failure {
            Failure::Config {
                code,
                message,
                problems,
            } => ConfigurationFailure {
                code,
                message: marshal_view::plain(&message),
                problems: problems.into_iter().map(plain_problem).collect(),
            },
            Failure::Store { detail } => ConfigurationFailure {
                code: "store_failed".into(),
                message: detail.map_or_else(
                    || "The token store refused the removal.".into(),
                    |detail| format!("The token store refused the removal ({detail})."),
                ),
                problems: Vec::new(),
            },
            failure => ConfigurationFailure {
                code: match &failure {
                    Failure::Busy(_) => "busy",
                    Failure::TimedOut => "not_answered",
                    Failure::Lost => "lost_contact",
                    Failure::NotServed(_) => "not_served",
                    _ => "refused",
                }
                .into(),
                message: failure.words(),
                problems: Vec::new(),
            },
        })
}

#[tauri::command]
pub async fn start_all(state: State<'_, AppState>) -> Result<(), String> {
    state.handle.act(Act::StartAll).await
}

#[tauri::command]
pub async fn stop_all(state: State<'_, AppState>) -> Result<(), String> {
    state.handle.act(Act::StopAll).await
}

#[tauri::command]
pub async fn build(state: State<'_, AppState>) -> Result<(), String> {
    state.handle.act(Act::Build).await
}

#[tauri::command]
pub async fn stop_build(state: State<'_, AppState>) -> Result<(), String> {
    state.handle.act(Act::StopBuild).await
}

#[tauri::command]
pub async fn try_again(state: State<'_, AppState>) -> Result<(), String> {
    state.handle.try_again().await
}

/// stores the token entered in the window. The token goes to the session as it arrived
/// and nowhere else: this function keeps no copy and writes no line.
#[tauri::command]
pub async fn set_token(
    state: State<'_, AppState>,
    repository: String,
    token: String,
) -> Result<(), String> {
    state.handle.set_token(repository, token).await
}

#[tauri::command]
pub async fn remove_token(state: State<'_, AppState>, repository: String) -> Result<(), String> {
    state.handle.remove_token(repository).await
}

/// turns the `[lifecycle]` setting `key` on or off; the agent writes it to config.toml.
#[tauri::command]
pub async fn set_setting(state: State<'_, AppState>, key: String, on: bool) -> Result<(), String> {
    state.handle.set_setting(key, on).await
}

/// opens Login Items & Extensions in System Settings, where the app's login item is
/// approved or added back. only macOS has it.
#[tauri::command]
pub fn open_login_items() -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        crate::login_item::open_settings();
        Ok(())
    }
    #[cfg(not(target_os = "macos"))]
    {
        Err("Login Items are part of macOS only.".to_string())
    }
}

#[tauri::command]
pub async fn set_organization_token(
    state: State<'_, AppState>,
    organization: String,
    token: String,
) -> Result<(), String> {
    state
        .handle
        .set_organization_token(organization, token)
        .await
}

#[tauri::command]
pub async fn remove_organization_token(
    state: State<'_, AppState>,
    organization: String,
) -> Result<(), String> {
    state.handle.remove_organization_token(organization).await
}

#[tauri::command]
pub fn hide_window<R: Runtime>(window: Window<R>) -> Result<(), String> {
    hide_main_window(&window).map_err(|error| error.to_string())
}

/// opens the job `pool`'s runner named `runner` is running, on github.com in the default
/// browser. The page names the runner and never an address: the session builds the
/// address from the pool's configured repository and the two numbers GitHub gave, and a
/// pool it does not know is refused. When the job has ended nothing opens, and the
/// pool's card says so.
#[tauri::command]
pub async fn open_job<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    pool: String,
    runner: String,
) -> Result<(), String> {
    let Some(page) = state.handle.open_job(pool, runner).await? else {
        return Ok(());
    };
    app.opener()
        .open_url(page, None::<&str>)
        .map_err(|error| format!("The job's page did not open: {error}"))
}

/// opens the log folder `folder` with `open` once the app has read it, so the failure
/// sentences never depend on the opener: a folder that is missing fails with "does not
/// exist", and one that cannot be read, or that `open` refuses, with "did not open" and
/// the reason as its source wrote it. `named` is how the window names the folder, never
/// its resolved path.
pub fn open_log_folder_with<E: Display>(
    folder: &Path,
    named: &str,
    open: impl FnOnce(&Path) -> Result<(), E>,
) -> Result<(), String> {
    let did_not_open =
        |reason: &dyn Display| format!("The log folder {named} did not open: {reason}");
    match std::fs::read_dir(folder) {
        Ok(_) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Err(format!("The log folder {named} does not exist."));
        }
        Err(error) => return Err(did_not_open(&error)),
    }
    open(folder).map_err(|error| did_not_open(&error))
}

/// the step that opens a folder: `tauri_plugin_opener::open_path`, which reads the path's
/// metadata first, so a failure reads as the io error that caused it. on macOS it waits
/// for `/usr/bin/open` to exit.
pub fn open_with_opener(folder: &Path) -> Result<(), tauri_plugin_opener::Error> {
    tauri_plugin_opener::open_path(folder, None::<&str>)
}

/// opens the host's own log folder in Explorer or the Finder. the page passes nothing:
/// the path is the one the app writes its own log in, built from the host's roots. it
/// runs off the main thread, since on macOS opening the folder waits for `/usr/bin/open`.
#[tauri::command(async)]
pub fn open_log_folder(state: State<'_, AppState>) -> Result<(), String> {
    open_log_folder_with(
        &state.log_folder,
        marshal_view::HOST.log_folder,
        open_with_opener,
    )
}

/// the question the confirmation window shows.
#[tauri::command]
pub fn read_confirmation(state: State<'_, AppState>) -> Result<Confirmation, String> {
    state
        .question()
        .ok_or_else(|| "There is nothing to confirm.".to_string())
}

/// the answer to the question: a yes does what was asked, and either answer closes the
/// window.
#[tauri::command]
pub async fn answer_confirmation<R: Runtime>(
    app: AppHandle<R>,
    state: State<'_, AppState>,
    accepted: bool,
) -> Result<(), String> {
    let asked = state.answer();
    confirmation::close(&app);
    let outcome = match asked {
        Some(asking) if accepted => match asking.then {
            Then::Act(act) => state.handle.act(act).await,
            Then::Quit => {
                state.handle.quit();
                Ok(())
            }
        },
        _ => Ok(()),
    };
    // the window that asked is gone, so nobody is left to show the failure
    if let Err(words) = &outcome {
        state
            .log
            .warn(&format!("The confirmed action did not run: {words}"));
    }
    outcome
}

/// the handler that routes the web view's calls to the commands above, which the app
/// and the tests that run the real capabilities register alike, so a command added here
/// is in both.
pub fn handler<R: Runtime>() -> impl Fn(Invoke<R>) -> bool + Send + Sync + 'static {
    tauri::generate_handler![
        read_view,
        configuration,
        start_all,
        stop_all,
        build,
        stop_build,
        try_again,
        set_token,
        remove_token,
        set_organization_token,
        remove_organization_token,
        set_setting,
        open_login_items,
        hide_window,
        read_confirmation,
        answer_confirmation,
        open_job,
        open_log_folder,
    ]
}
