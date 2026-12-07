//! what the session knows of the app's own update: what its latest check or install
//! found, and the failed update that stays until an update installs or a check finds
//! this version current.

use crate::seam::Checked;

/// what the latest check, or the latest install, found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum UpdateOutcome {
    #[default]
    NotChecked,
    UpToDate,
    /// a verified update is held, until it installs or is dropped.
    Waiting {
        version: String,
    },
    /// the feed or the download failed; `reason` is there where the failure says why.
    CheckFailed {
        reason: Option<CheckFailureReason>,
    },
    /// an update did not install; `UpdateStatus::failed` says which and why.
    UpdateFailed,
    /// the feed has no entry for this platform.
    NoEntry,
}

/// why a check failed, where the failure says why; any other failed check has none.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CheckFailureReason {
    /// the request did not reach the feed.
    FeedUnreachable,
    /// the feed was reached, but its answer is not a release.
    FeedContentsInvalid,
    /// the feed names a download address this app does not take.
    DownloadAddressRefused,
    /// the download of the update to `version` failed.
    DownloadFailed { version: String },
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

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UpdateStatus {
    pub latest: UpdateOutcome,
    /// the update that did not install, kept until a check finds this version current. an
    /// update that installs ends the app, so nothing here records that end.
    pub failed: Option<FailedUpdate>,
}

impl UpdateStatus {
    pub(crate) fn checked(&mut self, checked: &Checked) {
        match checked {
            Checked::UpToDate => {
                self.latest = UpdateOutcome::UpToDate;
                self.failed = None;
            }
            Checked::Verified(verified) => {
                self.latest = UpdateOutcome::Waiting {
                    version: verified.version().to_string(),
                };
            }
            Checked::Failed { reason, .. } => {
                self.latest = UpdateOutcome::CheckFailed {
                    reason: reason.clone(),
                };
            }
            Checked::NotVerified { version, .. } => {
                self.update_failed(version, UpdateFailureReason::SignatureNotVerified);
            }
            Checked::CannotReplace { version, reason } => {
                self.update_failed(version, UpdateFailureReason::CannotReplace(reason.clone()));
            }
            Checked::NoEntry => self.latest = UpdateOutcome::NoEntry,
        }
    }

    pub(crate) fn update_failed(&mut self, version: &str, reason: UpdateFailureReason) {
        self.latest = UpdateOutcome::UpdateFailed;
        self.failed = Some(FailedUpdate {
            version: version.to_string(),
            reason,
        });
    }
}
