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
use std::time::Duration;

use marshal_session::{Children, Later, Process, Processes};
use tauri_plugin_updater::Error;

use super::EXIT_POLL;

/// the bundle an executable runs from, `<bundle>/Contents/MacOS/<executable>`.
pub(super) fn bundle_of(executable: &Path) -> Result<PathBuf, String> {
    executable
        .ancestors()
        .nth(3)
        .filter(|path| path.extension().is_some_and(|extension| extension == "app"))
        .map(Path::to_path_buf)
        .ok_or_else(|| format!("{} is not inside an app bundle", executable.display()))
}

/// `Ok` when this user can exchange `bundle`: an entry can be made in its folder, and the
/// bundle belongs to the user who made it. Otherwise the updater's exchange would be
/// refused, and it would then ask for an administrator's password.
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
    let owner = fs::metadata(bundle)
        .map_err(|error| format!("{} cannot be read: {error}", bundle.display()))?
        .uid();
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
/// runs.
fn started(pid: u32) -> Result<Option<String>, String> {
    let output = Command::new("/bin/ps")
        .args(["-o", "lstart=", "-p"])
        .arg(pid.to_string())
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .map_err(|error| format!("/bin/ps could not be run: {error}"))?;
    let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
    // `ps` exits with 1 and prints nothing when no process has the ID
    Ok((output.status.success() && !text.is_empty()).then_some(text))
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
        Ok(started(pid)?.map(|start| Arc::new(Watch { pid, start }) as Arc<dyn Process>))
    }
}

struct Watch {
    pid: u32,
    start: String,
}

impl Process for Watch {
    /// a process that no longer runs, or a new one under the same ID, has exited; one that
    /// `ps` cannot be asked about is taken as still running.
    fn has_exited(&self) -> bool {
        started(self.pid).is_ok_and(|start| start.as_deref() != Some(self.start.as_str()))
    }

    fn wait(self: Arc<Self>, limit: Duration) -> Later<bool> {
        Box::pin(async move {
            let until = tokio::time::Instant::now() + limit;
            loop {
                if self.has_exited() {
                    return true;
                }
                if tokio::time::Instant::now() >= until {
                    return false;
                }
                tokio::time::sleep(EXIT_POLL).await;
            }
        })
    }
}
