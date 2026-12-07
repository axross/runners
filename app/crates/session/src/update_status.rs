//! what the session knows of the app's own update: what its latest check or install
//! found, and the failed update that stays until an update installs or a check finds
//! this version current.

use crate::seam::Checked;

/// what the latest check, or the latest install, found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Outcome {
    #[default]
    NotChecked,
    UpToDate,
    /// a verified update is held, until it installs or is dropped.
    Waiting {
        version: String,
    },
    /// the feed or the download failed, or the download did not verify.
    CheckFailed,
    UpdateFailed(FailedUpdate),
    /// the feed has no entry for this platform.
    NoEntry,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FailedUpdate {
    pub version: String,
    pub reason: Reason,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reason {
    InstallerNotStarted,
    /// the agent did not end within 60 s, so its installer was not started.
    AgentNotEnded,
    /// the agent's end could not be watched, so its installer was not started.
    AgentNotWatched,
    /// the Mac app cannot replace itself, so nothing is downloaded: `replaceable`'s reason.
    CannotReplace(String),
    /// the Mac's bundle was not exchanged after the drain: the updater's own reason.
    BundleNotExchanged(String),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UpdateStatus {
    pub latest: Outcome,
    pub failed: Option<FailedUpdate>,
}

impl UpdateStatus {
    pub(crate) fn checked(&mut self, checked: &Checked) {
        self.latest = match checked {
            Checked::UpToDate => {
                self.failed = None;
                Outcome::UpToDate
            }
            Checked::Verified(verified) => Outcome::Waiting {
                version: verified.version().to_string(),
            },
            Checked::Failed(_) => Outcome::CheckFailed,
            Checked::CannotReplace { version, reason } => {
                self.update_failed(version, Reason::CannotReplace(reason.clone()));
                return;
            }
            Checked::NoEntry => Outcome::NoEntry,
        };
    }

    pub(crate) fn update_failed(&mut self, version: &str, reason: Reason) {
        let failed = FailedUpdate {
            version: version.to_string(),
            reason,
        };
        self.latest = Outcome::UpdateFailed(failed.clone());
        self.failed = Some(failed);
    }

    pub(crate) fn installer_started(&mut self) {
        self.failed = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn failed_installer() -> UpdateStatus {
        let mut status = UpdateStatus::default();
        status.update_failed("1.4.0", Reason::InstallerNotStarted);
        status
    }

    #[test]
    fn an_installer_that_starts_ends_the_failed_update() {
        let mut status = failed_installer();
        assert!(status.failed.is_some());
        status.installer_started();
        assert_eq!(status.failed, None);
    }

    #[test]
    fn an_installer_that_starts_with_no_failed_update_leaves_none() {
        let mut status = UpdateStatus::default();
        status.installer_started();
        assert_eq!(status, UpdateStatus::default());
    }
}
