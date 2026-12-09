//! what the session knows of the app's own update: what its latest check or install
//! found, and the failed update that stays until an update installs or a check finds
//! this version current.

use marshal_view::UpdateState;
pub use marshal_view::{FailedUpdate, UpdateFailureReason, UpdateOutcome};

use crate::seam::Checked;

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

    /// the status as the view takes it: `checked_ms` is when the latest check that finished
    /// began, `next_check_ms` when the next is due, and `cannot_drain` the connected agent's
    /// version when it does not drain.
    pub(crate) fn for_view(
        &self,
        checked_ms: Option<u64>,
        next_check_ms: Option<u64>,
        cannot_drain: Option<String>,
    ) -> UpdateState {
        UpdateState {
            latest: self.latest.clone(),
            failed: self.failed.clone(),
            checked_ms,
            next_check_ms,
            cannot_drain,
        }
    }
}
