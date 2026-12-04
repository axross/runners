//! the Mac's part of an update: the updater exchanges `Marshal.app` in place, so the app
//! first checks that its bundle can be exchanged without an administrator's password, and
//! afterwards starts a shell that opens the new bundle once this process has exited. The
//! agent's process is watched through the child this app started, or else with `/bin/ps`,
//! matched by its start time so that a reused process ID is not taken for the agent.

use std::fs;
use std::os::unix::fs::MetadataExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Arc;

use marshal_session::{Children, Process, Processes, bundle_of};
use tauri_plugin_updater::Error;

/// the bundle this app runs from, or why it has none. The plugin replaces the app at two
/// parents above the executable and only requires the executable to sit in `Contents/MacOS`;
/// `marshal_session::bundle_of` also requires a folder named `*.app` there, so the bundle it
/// returns is always the one the plugin replaces.
pub(super) fn own_bundle(executable: &Path) -> Result<PathBuf, String> {
    bundle_of(executable)
        .map(Path::to_path_buf)
        .ok_or_else(|| not_in_a_bundle(executable))
}

fn not_in_a_bundle(executable: &Path) -> String {
    format!("{} is not inside an app bundle", executable.display())
}

/// `Ok` when this user can exchange `bundle`: an entry can be made in its folder, and the
/// bundle belongs to the user who made it. Otherwise the updater's exchange would be
/// refused, and it would then ask for an administrator's password. The owner is the one of
/// the path itself, not of a symlink's target, because the updater moves the path.
pub(super) fn replaceable(bundle: &Path) -> Result<(), String> {
    let folder = bundle
        .parent()
        .ok_or_else(|| format!("{} has no folder", bundle.display()))?;
    let probe = folder.join(format!(".marshal-update-{}", std::process::id()));
    let made = fs::File::create_new(&probe).and_then(|file| file.metadata());
    let _ = fs::remove_file(&probe);
    let mine = made
        .map_err(|error| format!("{} cannot be changed: {error}", folder.display()))?
        .uid();
    let owner = fs::symlink_metadata(bundle)
        .map_err(|error| format!("{} cannot be read: {error}", bundle.display()))?
        .uid();
    owned_by(bundle, owner, mine)
}

/// `Ok` when the bundle's owner is the user whose entry was just made, the user the
/// exchange runs as.
pub(super) fn owned_by(bundle: &Path, owner: u32, mine: u32) -> Result<(), String> {
    if owner != mine {
        return Err(format!(
            "{} belongs to another user, so it cannot be replaced without a password",
            bundle.display()
        ));
    }
    Ok(())
}

/// what a failed install says: for an old bundle the updater could not put back, where it
/// was kept and how to restore it.
pub(super) fn install_failure(error: Error, bundle: &Path) -> String {
    match error {
        Error::PreviousAppNotRestored(kept) => format!(
            "the update could not be installed and the previous version could not be put back; it was kept at {}, so move it back to {} to run Marshal again",
            kept.display(),
            bundle.display()
        ),
        other => other.to_string(),
    }
}

/// waits in `/bin/sh` for the process `$1` to exit, then runs `$2` on the bundle `$3`.
const RELAUNCH: &str =
    "while /bin/kill -0 \"$1\" 2>/dev/null; do /bin/sleep 0.2; done; exec \"$2\" \"$3\"";

const OPEN: &str = "/usr/bin/open";

/// starts the shell that opens the new bundle, at the same path, once this process has
/// exited.
pub(super) fn relaunch(bundle: &Path) -> Result<(), String> {
    open_after_exit(Path::new(OPEN), std::process::id(), bundle)
}

/// starts the shell that runs `opener` on `bundle` once the process `pid` has exited; the
/// shell is in its own process group, so the app's end does not end it.
pub(super) fn open_after_exit(opener: &Path, pid: u32, bundle: &Path) -> Result<(), String> {
    Command::new("/bin/sh")
        .args(["-c", RELAUNCH, "sh"])
        .arg(pid.to_string())
        .arg(opener)
        .arg(bundle)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .process_group(0)
        .spawn()
        .map(drop)
        .map_err(|error| format!("the new app could not be started: {error}"))
}

/// when the process `pid` started, as `/bin/ps` gives it, or `None` when no such process
/// runs. `ps` is run in the C locale and UTC, so the text it gives for one process is the
/// same at every look, whatever the time zone or its rules do in between.
fn started(pid: u32) -> Result<Option<String>, String> {
    let output = Command::new("/bin/ps")
        .args(["-o", "lstart=", "-p"])
        .arg(pid.to_string())
        .env("TZ", "UTC")
        .env("LC_ALL", "C")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map_err(|error| format!("/bin/ps could not be run: {error}"))?;
    let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
    answer(pid, output.status.code(), text)
}

/// what `ps` said of `pid`: it exits with 0 and prints the start of a process that runs,
/// and with 1 and nothing when no process has the ID. Any other outcome is no answer, so
/// that a `ps` that cannot be asked never reads as a process that has gone.
pub(super) fn answer(pid: u32, code: Option<i32>, text: String) -> Result<Option<String>, String> {
    match (code, text.is_empty()) {
        (Some(0), false) => Ok(Some(text)),
        (Some(1), true) => Ok(None),
        _ => Err(format!(
            "/bin/ps gave no answer for process {pid}: exit {}, output {text:?}",
            code.map_or_else(|| "by a signal".to_string(), |code| code.to_string())
        )),
    }
}

/// watches the agent's process: the child this app started, whose end its own wait
/// reports, or any other process by ID and start time.
pub struct Watched {
    children: Arc<Children>,
}

impl Watched {
    pub fn new(children: Arc<Children>) -> Self {
        Self { children }
    }
}

impl Processes for Watched {
    fn open(&self, pid: u32) -> Result<Option<Arc<dyn Process>>, String> {
        if let Some(child) = self.children.get(pid) {
            return Ok(Some(child));
        }
        Ok(started(pid)?.map(|start| Arc::new(Watch::at(pid, start)) as Arc<dyn Process>))
    }
}

pub(super) struct Watch {
    pid: u32,
    start: String,
}

impl Watch {
    /// the process `pid` that started at `start`, as `ps` gave it.
    pub(super) fn at(pid: u32, start: String) -> Self {
        Self { pid, start }
    }
}

impl Process for Watch {
    fn has_exited(&self) -> bool {
        exited(&self.start, &started(self.pid))
    }
}

/// whether a process recorded as started at `recorded` has exited, given what `ps` says now:
/// no process under the ID, or one that started at another time, is an exit. An `Err`, a
/// `ps` that could not be asked, is never an exit: the process is taken as still running.
pub(super) fn exited(recorded: &str, now: &Result<Option<String>, String>) -> bool {
    match now {
        Ok(start) => start.as_deref() != Some(recorded),
        Err(_) => false,
    }
}
