//! what the session knows of the app's own update: what its latest check or install
//! found, and the failed update that stays until an update installs or a check finds
//! this version current.

use marshal_view::UpdateInfo;
pub use marshal_view::{FailedUpdate, UpdateFailureReason, UpdateOutcome};

use crate::seam::Checked;

/// when the feed was read and when it is read next, in milliseconds since the Unix epoch,
/// which the window words; the session's own schedule runs on a clock no time of day is
/// read from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct CheckTimes {
    /// when the check under way began.
    pub began: Option<u64>,
    /// when the latest check that finished began.
    pub last: Option<u64>,
    pub next: Option<u64>,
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

impl UpdateStatus {
    pub(crate) fn for_view(&self, times: CheckTimes, agent_cannot_drain: bool) -> UpdateInfo {
        UpdateInfo {
            latest: self.latest.clone(),
            failed: self.failed.clone(),
            checked_ms: times.last,
            next_check_ms: times.next,
            agent_cannot_drain,
        }
    }
}
