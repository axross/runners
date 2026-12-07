//! what the session needs from the world, as traits, so its tests run it against fakes
//! and a clock that jumps: the connection to the agent, the start of the agent, the
//! time, the log, the screen, for updates the feed, the agent's process and the record
//! kept across an update, and on macOS the login item and its record.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use marshal_cli::agent::Launch;
use marshal_cli::agent::config::{ConfigChange, ConfigRead, Problem};
use marshal_cli::agent::snapshot::Snapshot;
use marshal_cli::agent::wire::UpdateEnding;
use marshal_cli::github_status::GithubStatus;
use marshal_view::{Clock, View};
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;

/// what the session asks of a connected agent.
#[derive(Debug)]
pub enum Method {
    /// what a fresh launch sends: the agent starts the runners as
    /// `start_runners_on_launch` says.
    Launch,
    StartAll,
    StopAll,
    Build,
    Quit,
    /// token-bearing methods use a [`Secret`](marshal_cli::runtime::secret::Secret)
    /// whose `Debug` hides it.
    TokenSet {
        repository: String,
        token: marshal_cli::runtime::secret::Secret,
    },
    TokenRemove {
        repository: String,
    },
    OrganizationTokenSet {
        organization: String,
        token: marshal_cli::runtime::secret::Secret,
    },
    OrganizationTokenRemove {
        organization: String,
    },
    /// writes one `[lifecycle]` setting, named by its key.
    LifecycleSet {
        key: String,
        on: bool,
    },
}

/// what the editor asks of the agent's configuration methods.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ConfigRequest {
    Read,
    /// the write path's operations, as `config_edit` takes them, against the file at
    /// `revision`; with `check` nothing is written.
    Edit {
        revision: String,
        edits: serde_json::Value,
        check: bool,
    },
    Reload {
        revision: String,
        check: bool,
    },
    /// the optional, separately chosen clean-up after an apply. No token is read.
    RemoveReleasedToken {
        repository: String,
    },
}

/// the agent's answer to a [`ConfigRequest`].
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum ConfigAnswer {
    Read(ConfigRead),
    Change(ConfigChange),
    TokenRemoved,
}

/// why a call got no result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failure {
    /// the agent answered `busy`.
    Busy(String),
    /// a configuration method, or a `[lifecycle]` setting's write, was refused with one
    /// of its own codes, such as `config_changed` or `config_invalid`, with the
    /// problems the agent named.
    Config {
        code: String,
        message: String,
        problems: Vec<Problem>,
    },
    /// the token store failed; `detail` is its kind and code, when the agent gave them.
    Store {
        detail: Option<String>,
    },
    /// the agent refused, or failed, in its own words.
    Refused(String),
    /// the connection ended.
    Lost,
    /// the call took longer than it may on a connection that is still open, so the
    /// agent may yet do it.
    TimedOut,
    /// the agent does not serve the method, or does not list the topic.
    NotServed(String),
    /// the agent ended this connection's `github` subscription for want of renewal.
    NotSubscribed,
    Other(String),
}

impl Failure {
    /// the words the page is given, which hold no token.
    #[must_use]
    pub fn words(&self) -> String {
        match self {
            Self::Busy(_) => "The agent is busy. Try again in a moment.".to_string(),
            Self::Store { .. } => "The token store refused the request.".to_string(),
            Self::Refused(words) | Self::Other(words) => marshal_view::plain(words),
            Self::Config { message, .. } => marshal_view::plain(message),
            Self::Lost => "Marshal has lost contact with the agent.".to_string(),
            Self::TimedOut => {
                "The agent has not answered yet. The list shows what it is doing.".to_string()
            }
            Self::NotServed(method) => {
                format!("This agent does not offer {}.", marshal_view::plain(method))
            }
            Self::NotSubscribed => "The agent ended the GitHub subscription.".to_string(),
        }
    }
}

/// why no connection was made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DialError {
    /// nothing answers at the channel.
    NoAgent,
    /// the channel exists and the agent did not complete the handshake in 5 s.
    NotAnswering,
    /// the agent answered `busy`.
    Busy,
    /// the lock is held and the channel does not answer protocol version 2, or answers
    /// as another user's process.
    LockHeld,
    Failed(String),
}

/// what the agent sends unasked, as the session reads it.
#[derive(Debug)]
pub enum Pushed {
    Snapshot(Box<Snapshot>),
    /// the `github` topic's value, whole.
    Github(Box<GithubStatus>),
    Heartbeat,
    /// the agent is about to end, for this reason (an open set), with what an end for an
    /// update adds.
    Ending {
        reason: String,
        update: Option<UpdateEnding>,
    },
    /// the connection ended.
    Closed,
}

/// one live connection to the agent.
pub trait Link: Send + Sync + 'static {
    fn subscribe(&self) -> impl Future<Output = Result<(), Failure>> + Send;
    /// subscribes this connection to the `github` topic; an agent that does not list the
    /// topic answers [`Failure::NotServed`], and one with no room [`Failure::Busy`].
    fn subscribe_github(&self) -> impl Future<Output = Result<(), Failure>> + Send;
    /// renews this connection's `github` subscription; [`Failure::NotSubscribed`] when
    /// the agent has ended it.
    fn renew_github(&self) -> impl Future<Output = Result<(), Failure>> + Send;
    fn call(&self, method: Method) -> impl Future<Output = Result<(), Failure>> + Send;
    /// asks the agent to drain for an update to `version`; the answer is the agent's
    /// process ID when it gave one.
    fn drain_for_update(
        &self,
        version: &str,
    ) -> impl Future<Output = Result<Option<u32>, Failure>> + Send;
    /// calls a configuration method, or separately removes a released repository's token.
    fn config(
        &self,
        request: ConfigRequest,
    ) -> impl Future<Output = Result<ConfigAnswer, Failure>> + Send;
}

/// what the agent said of itself in `welcome`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AgentInfo {
    /// the agent's own version.
    pub version: String,
    /// whether it lists `drain_for_update`.
    pub drains: bool,
    /// whether it lists `config_read`, `config_edit` and `config_reload`, without which
    /// the window offers no editor.
    pub edits: bool,
}

/// a connection and what the agent sends on it.
pub struct Connected<L> {
    pub link: L,
    pub pushes: mpsc::UnboundedReceiver<Pushed>,
    pub agent: AgentInfo,
}

/// makes connections to this user's agent.
pub trait Dial: Send + Sync + 'static {
    type Link: Link;

    /// connects and completes the handshake; the library's client gives up after 5 s.
    fn dial(&self) -> impl Future<Output = Result<Connected<Self::Link>, DialError>> + Send;
}

/// starts the agent from the app's own executable.
pub trait Launcher: Send + Sync + 'static {
    /// starts the agent as a detached process with no console window, or says why not:
    /// a missing or changed executable is never started.
    fn start_agent(&self, launch: Launch) -> Result<(), String>;
}

/// the time, wall-clock and local.
pub trait TimeSource: Send + Sync + 'static {
    fn clock(&self) -> Clock;

    /// the time alone in milliseconds since the Unix epoch, for a caller that needs no
    /// local offset.
    fn now_ms(&self) -> u64 {
        self.clock().now_ms
    }
}

/// the app's log; no line ever holds a token.
pub trait Log: Send + Sync + 'static {
    fn info(&self, line: &str);
    fn warn(&self, line: &str);
}

/// what the windows, the menu and the icon are shown: the view, what the live region
/// says with it, and the view's revision.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Shown {
    pub view: View,
    pub announce: Vec<String>,
    /// grows by one with each view the session shows, so the page can tell a view that
    /// is older than the one it has when the two reach it by different routes.
    pub revision: u64,
}

/// the screen: called from the session's task whenever what is shown changes.
pub trait Present: Send + Sync + 'static {
    fn present(&self, shown: &Shown);
}

/// a future a seam returns, which a trait object can name.
pub type Later<T> = Pin<Box<dyn Future<Output = T> + Send>>;

/// the update feed: what a check found, after its download verified.
pub trait Updater: Send + Sync + 'static {
    /// reads the feed and, for a release the app takes, downloads its installer and
    /// verifies it. a check never installs.
    fn check(&self) -> Later<Checked>;
}

/// why a check failed, where the failure says why; any other failed check has none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CheckFailureReason {
    FeedUnreachable,
    /// the feed was reached, but its answer is not a release.
    FeedContentsInvalid,
    DownloadAddressRefused,
    DownloadFailed {
        version: String,
    },
}

/// what a check of the update feed found; `V` is the update it verified.
pub enum Checked<V = Box<dyn Verified>> {
    /// the feed offers nothing newer than this app.
    UpToDate,
    Verified(V),
    /// the feed could not be read, or the download not made; the text is for the log, and
    /// `reason` is there where the failure says why.
    Failed {
        why: String,
        reason: Option<CheckFailureReason>,
    },
    /// the download of the update to `version` did not verify; the text is for the log.
    NotVerified {
        version: String,
        why: String,
    },
    /// the Mac copy cannot replace itself, so the update to `version` is not downloaded.
    CannotReplace {
        version: String,
        reason: String,
    },
    /// the feed has no entry for this platform.
    NoEntry,
}

impl<V> Checked<V> {
    pub fn map<W>(self, verified: impl FnOnce(V) -> W) -> Checked<W> {
        match self {
            Self::UpToDate => Checked::UpToDate,
            Self::Verified(update) => Checked::Verified(verified(update)),
            Self::Failed { why, reason } => Checked::Failed { why, reason },
            Self::NotVerified { version, why } => Checked::NotVerified { version, why },
            Self::CannotReplace { version, reason } => Checked::CannotReplace { version, reason },
            Self::NoEntry => Checked::NoEntry,
        }
    }
}

/// why an update did not install; the text is for the log.
#[derive(Debug, Clone)]
pub enum InstallError {
    /// the installer did not start.
    Installer(String),
    /// the Mac's bundle was not exchanged; the text is the updater's own reason, kept as
    /// written.
    Bundle(String),
    /// the Mac's bundle was exchanged, but the shell that opens the new one did not
    /// start; the text is the reason, kept as written.
    Relaunch(String),
}

/// a downloaded update whose signature verified, held until it is installed or dropped.
pub trait Verified: Send + 'static {
    /// the version it installs.
    fn version(&self) -> &str;

    /// installs it. On Windows it starts the installer, which replaces Marshal and asks,
    /// through `AUTOLAUNCHAPP`, for the new app to start, which only an MSI that honours
    /// it does, and the app's process ends here when the installer started, so `Ok`
    /// returns only to a test. On the Mac it replaces the bundle in place and starts a
    /// shell that opens the new one once this process has exited, and `Ok` returns so the
    /// session can end the app.
    fn install(self: Box<Self>) -> Result<(), InstallError>;
}

/// the agent's process, which the app waits on before it installs.
pub trait Processes: Send + Sync + 'static {
    /// a handle to the process `pid`, or `None` when no such process runs.
    fn open(&self, pid: u32) -> Result<Option<Arc<dyn Process>>, String>;
}

/// how often the default `wait` looks at whether a process has exited.
const EXIT_POLL: Duration = Duration::from_millis(250);

/// a handle to a process, which stays the same process while the handle is open.
pub trait Process: Send + Sync + 'static {
    fn has_exited(&self) -> bool;

    /// waits at most `limit` for the process to exit; `true` when it has. It looks at
    /// `has_exited` every 250 ms; a handle that is told of the exit may wait on that
    /// instead.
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

/// where the app does not update itself: no process is watched and no record is kept.
pub struct NoUpdates;

impl Processes for NoUpdates {
    fn open(&self, _pid: u32) -> Result<Option<Arc<dyn Process>>, String> {
        Err("this build does not watch processes".to_string())
    }
}

impl Record for NoUpdates {
    fn write(&self, _version: &str, _at_ms: u64, _stopped: bool) -> Result<(), String> {
        Ok(())
    }

    fn remove(&self) {}
}

/// what macOS reports of the app's login item.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoginStatus {
    Enabled,
    NotRegistered,
    /// registered, and waiting for the maintainer's approval in Login Items, which macOS
    /// also reports once that approval is withdrawn.
    RequiresApproval,
    /// what macOS 27 reports for a Marshal that has never registered; the app reads it as
    /// not registered.
    NotFound,
}

/// why macOS refused a change to the login item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoginItemError {
    /// `SMAppService`'s error code.
    pub code: u32,
    pub message: String,
}

impl std::fmt::Display for LoginItemError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "{} (code {})", self.message, self.code)
    }
}

/// the app's login item on macOS: `SMAppService`'s main-app item.
pub trait LoginItemService: Send + Sync + 'static {
    fn status(&self) -> LoginStatus;
    fn register(&self) -> Result<(), LoginItemError>;
    fn unregister(&self) -> Result<(), LoginItemError>;
}

/// the record that Marshal registered its login item itself.
pub trait LoginItemRecord: Send + Sync + 'static {
    fn exists(&self) -> bool;
    fn write(&self) -> Result<(), String>;
    /// removing a record that does not exist succeeds.
    fn remove(&self) -> Result<(), String>;
}

/// the one-shot record of how the runners stood when the agent ended for an update.
pub trait Record: Send + Sync + 'static {
    /// writes whether the runners stay stopped after the update to `version`: stopped
    /// by you or by a signal, rather than running.
    fn write(&self, version: &str, at_ms: u64, stopped: bool) -> Result<(), String>;
    fn remove(&self);
}
