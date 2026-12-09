//! the "Updates" row of the "Marshal" group: the app's update state in plain words, from
//! the session's latest outcome and the update that did not install. The row warns of
//! nothing and links to nothing, and it raises no chip.

use crate::settings::MarshalRow;
use crate::state::Context;
use crate::summary::updating;
use crate::text::{capitalised, plain};

/// what the latest check, or the latest install, found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum UpdateOutcome {
    #[default]
    NotChecked,
    UpToDate,
    /// a verified update is held, until it installs or is dropped; the drain, once the
    /// agent has begun it, comes from the snapshot.
    Waiting {
        version: String,
    },
    /// the feed or the download failed; `reason` is there where the failure says why.
    CheckFailed {
        reason: Option<CheckFailureReason>,
    },
    /// an update did not install; [`UpdateInfo::failed`] says which and why.
    UpdateFailed,
    /// the feed has no entry for this platform.
    NoEntry,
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FailedUpdate {
    pub version: String,
    pub reason: UpdateFailureReason,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateFailureReason {
    /// the download's signature did not verify, or names no version.
    SignatureNotVerified,
    InstallerNotStarted,
    /// the agent did not end within 60 s, so its installer was not started.
    AgentNotEnded,
    /// the agent's end could not be watched, so its installer was not started.
    AgentNotWatched,
    /// the Mac app cannot replace itself, so nothing is downloaded: `replaceable`'s reason.
    CannotReplace(String),
    /// the Mac's bundle was not exchanged after the drain: the updater's own reason.
    BundleNotExchanged(String),
    /// the Mac's bundle was exchanged after the drain, but the new app could not be
    /// started: the reason, kept as written.
    NewAppNotStarted(String),
}

/// what the app knows of its own update, as the row shows it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UpdateInfo {
    pub latest: UpdateOutcome,
    /// the update that did not install, kept until an update installs or a check finds
    /// this version current, whatever the latest outcome is.
    pub failed: Option<FailedUpdate>,
    /// when the latest check began, in milliseconds since the Unix epoch.
    pub checked_ms: Option<u64>,
    /// when the next check is due, in the same unit.
    pub next_check_ms: Option<u64>,
    /// the connected agent does not drain for an update.
    pub agent_cannot_drain: bool,
}

const PUBLISHING_ERROR: &str =
    "This is a publishing error: report it at github.com/axross/runners/issues.";

/// the words end with a full stop, and only one.
fn with_full_stop(words: String) -> String {
    let words = words.trim_end();
    if words.ends_with('.') {
        words.to_string()
    } else {
        format!("{words}.")
    }
}

/// a first line and, in the low tone, a second.
struct Lines {
    first: String,
    second: Option<String>,
}

impl Lines {
    fn new(first: String, second: impl IntoIterator<Item = Option<String>>) -> Self {
        let second: Vec<String> = second.into_iter().flatten().collect();
        Self {
            first,
            second: (!second.is_empty()).then(|| second.join(" ")),
        }
    }

    fn one(first: String) -> Self {
        Self::new(first, [])
    }
}

fn failure(failed: &FailedUpdate, again: Option<String>) -> Lines {
    let version = plain(&failed.version);
    let did_not_install = |why: &str| {
        Lines::new(
            with_full_stop(format!("The update to {version} did not install: {why}")),
            [again.clone()],
        )
    };
    match &failed.reason {
        UpdateFailureReason::SignatureNotVerified => {
            did_not_install("its download's signature did not verify")
        }
        UpdateFailureReason::InstallerNotStarted => did_not_install("its installer did not start"),
        UpdateFailureReason::AgentNotEnded => {
            did_not_install("the agent did not end within 60 s, so its installer was not started")
        }
        UpdateFailureReason::AgentNotWatched => did_not_install(
            "Marshal could not watch the agent end, so its installer was not started",
        ),
        UpdateFailureReason::BundleNotExchanged(reason) => did_not_install(&plain(reason)),
        UpdateFailureReason::CannotReplace(reason) => Lines::new(
            with_full_stop(format!(
                "The update to {version} cannot install, because Marshal cannot replace itself: {}",
                plain(reason)
            )),
            [Some(
                "Nothing is downloaded or installed until you own Marshal.app and can change its \
                 folder, for example in ~/Applications, or until you install Marshal again from \
                 the disk image."
                    .to_string(),
            )],
        ),
        UpdateFailureReason::NewAppNotStarted(reason) => Lines::new(
            with_full_stop(format!(
                "The update to {version} is installed, but Marshal did not open it: {}",
                plain(reason)
            )),
            [Some(format!(
                "Quit Marshal and open it again to run {version}."
            ))],
        ),
    }
}

fn check_failed(reason: Option<&CheckFailureReason>, when: &str, again: Option<String>) -> Lines {
    let (first, publishing) = match reason {
        None => (format!("Could not check for updates{when}"), false),
        Some(CheckFailureReason::FeedUnreachable) => (
            format!("Could not check for updates{when}: the update feed could not be reached"),
            false,
        ),
        Some(CheckFailureReason::FeedContentsInvalid) => (
            format!("Could not check for updates{when}: the update feed's contents are not valid"),
            true,
        ),
        Some(CheckFailureReason::DownloadAddressRefused) => (
            format!(
                "Could not check for updates{when}: the feed names a download address Marshal \
                 does not take"
            ),
            true,
        ),
        Some(CheckFailureReason::DownloadFailed { version }) => (
            format!("Could not download the update to {}{when}", plain(version)),
            false,
        ),
    };
    Lines::new(
        with_full_stop(first),
        [publishing.then(|| PUBLISHING_ERROR.to_string()), again],
    )
}

/// the lines of a verified update: the drain once the agent has begun it, else that it
/// is held, with why nothing installs yet.
fn waiting(context: &Context<'_>, info: &UpdateInfo, version: &str) -> Lines {
    if let Some(drain) = updating(context) {
        return Lines::one(with_full_stop(capitalised(&drain)));
    }
    let agent = context
        .snapshot
        .map(|snapshot| plain(&snapshot.agent.version))
        .filter(|version| info.agent_cannot_drain && !version.is_empty());
    let why = match agent {
        Some(agent) => format!(
            "The agent, version {agent}, cannot wait for its runners to finish, so nothing \
             installs while it runs."
        ),
        None => "It installs once the running jobs have finished.".to_string(),
    };
    Lines::new(
        format!("Marshal {} is downloaded and verified.", plain(version)),
        [Some(why)],
    )
}

/// the row: the latest outcome's lines, then the first line of the update that did not
/// install when the latest outcome is another one. A Mac copy that cannot replace itself
/// is not named while an update waits, because that check found the copy replaceable.
pub(crate) fn row(context: &Context<'_>) -> MarshalRow {
    let default = UpdateInfo::default();
    let info = context.input.updates.unwrap_or(&default);
    let clock = &context.input.clock;
    let checked = info.checked_ms.map(|at| clock.when_with_day(at));
    let when = checked
        .as_ref()
        .map_or_else(String::new, |time| format!(" {time}"));
    let last_checked = checked.map(|time| format!("Last checked {time}."));
    let again = info
        .next_check_ms
        .map(|at| format!("Marshal checks again {}.", clock.when_ahead(at)));
    let lines = match (&info.latest, &info.failed) {
        (UpdateOutcome::UpdateFailed, Some(failed)) => failure(failed, again),
        // a failed update always records which; with none there is nothing to say
        (UpdateOutcome::NotChecked | UpdateOutcome::UpdateFailed, _) => {
            Lines::one("Not checked yet.".to_string())
        }
        (UpdateOutcome::UpToDate, _) => Lines::new("Up to date.".to_string(), [last_checked]),
        (UpdateOutcome::NoEntry, _) => Lines::new(
            "The update feed has no entry for this computer, so Marshal cannot update itself."
                .to_string(),
            [Some(PUBLISHING_ERROR.to_string()), last_checked],
        ),
        (UpdateOutcome::CheckFailed { reason }, _) => check_failed(reason.as_ref(), &when, again),
        (UpdateOutcome::Waiting { version }, _) => waiting(context, info, version),
    };
    let held = matches!(info.latest, UpdateOutcome::Waiting { .. });
    let latest_failed = matches!(info.latest, UpdateOutcome::UpdateFailed);
    let recorded = info.failed.as_ref().filter(|failed| {
        !latest_failed && !(held && matches!(failed.reason, UpdateFailureReason::CannotReplace(_)))
    });
    MarshalRow {
        term: "Updates".to_string(),
        value: lines.first,
        path: false,
        note: lines.second,
        after: recorded
            .map(|failed| failure(failed, None).first)
            .into_iter()
            .collect(),
        button: None,
    }
}
