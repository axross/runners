//! what the session knows of the update after each check and each install: the five
//! outcomes of a check, the reason an update failed to install, and the failed update that
//! stays until an update installs or a check finds this version current.

use marshal_cli::agent::Launch;
use marshal_session::{CHECK_EVERY, EXIT_WITHIN, FailedUpdate, Outcome, Reason, UpdateStatus};

use crate::support::{Agent, Running, Updates, World, secs, start, start_as};
use crate::update::offered_with;

const PID: u32 = 4242;
const CANNOT_REPLACE: &str = "/Applications cannot be changed: Permission denied (os error 13)";

async fn status(session: &Running) -> UpdateStatus {
    session.handle.update_status().await.unwrap()
}

fn failed(reason: Reason) -> FailedUpdate {
    FailedUpdate {
        version: "1.4.0".into(),
        reason,
    }
}

/// an app at 1.3.0 whose first check is what `updates` says, with a running agent that
/// drains.
async fn checked_first(updates: Updates) -> (Agent, Running) {
    updates.process(PID);
    offered_with(updates).await
}

/// as `checked_first` for an update that is offered, whose installer then reaches the
/// point `agent` and the updates are scripted for.
async fn offered_and_ended(updates: Updates) -> Running {
    updates.offer("1.4.0");
    let (agent, session) = checked_first(updates).await;
    agent.end_for_update("1.4.0", false);
    agent.close();
    session
}

#[tokio::test(start_paused = true)]
async fn a_session_that_has_not_checked_says_so() {
    let session = start(World::default());
    session.settle().await;
    assert_eq!(status(&session).await, UpdateStatus::default());
    assert_eq!(status(&session).await.latest, Outcome::NotChecked);
}

#[tokio::test(start_paused = true)]
async fn a_feed_with_nothing_newer_is_up_to_date() {
    let updates = Updates::default();
    updates.up_to_date();
    let (_agent, session) = checked_first(updates).await;
    assert_eq!(status(&session).await.latest, Outcome::UpToDate);
}

#[tokio::test(start_paused = true)]
async fn a_verified_update_is_waiting_with_its_version() {
    let updates = Updates::default();
    updates.offer("1.4.0");
    let (_agent, session) = checked_first(updates).await;
    assert_eq!(
        status(&session).await,
        UpdateStatus {
            latest: Outcome::Waiting {
                version: "1.4.0".into()
            },
            failed: None
        }
    );
}

#[tokio::test(start_paused = true)]
async fn a_check_that_failed_is_a_failed_check_and_no_failed_update() {
    let updates = Updates::default();
    updates.fail_check("timed out");
    let (_agent, session) = checked_first(updates).await;
    assert_eq!(
        status(&session).await,
        UpdateStatus {
            latest: Outcome::CheckFailed,
            failed: None
        }
    );
}

#[tokio::test(start_paused = true)]
async fn a_feed_with_no_entry_for_this_platform_is_no_entry() {
    let updates = Updates::default();
    updates.no_entry();
    let (_agent, session) = checked_first(updates).await;
    assert_eq!(
        status(&session).await,
        UpdateStatus {
            latest: Outcome::NoEntry,
            failed: None
        }
    );
}

#[tokio::test(start_paused = true)]
async fn a_copy_that_cannot_replace_itself_is_a_failed_update_with_its_reason() {
    let updates = Updates::default();
    updates.cannot_replace("1.4.0", CANNOT_REPLACE);
    let (_agent, session) = checked_first(updates).await;
    let reason = failed(Reason::CannotReplace(CANNOT_REPLACE.into()));
    assert_eq!(
        status(&session).await,
        UpdateStatus {
            latest: Outcome::UpdateFailed(reason.clone()),
            failed: Some(reason)
        }
    );
}

fn no_release_lines(session: &Running) -> usize {
    session
        .log
        .lines()
        .iter()
        .filter(|line| line.as_str() == "The update feed has no release this app takes.")
        .count()
}

#[tokio::test(start_paused = true)]
async fn the_checks_that_find_no_update_to_hold_log_the_one_line_they_always_did() {
    for found in [Updates::up_to_date, Updates::no_entry] {
        let updates = Updates::default();
        found(&updates);
        let (_agent, session) = checked_first(updates).await;
        assert_eq!(no_release_lines(&session), 1);
    }
    let updates = Updates::default();
    updates.cannot_replace("1.4.0", CANNOT_REPLACE);
    let (_agent, session) = checked_first(updates).await;
    assert_eq!(no_release_lines(&session), 1);
}

#[tokio::test(start_paused = true)]
async fn an_installer_that_does_not_start_is_the_reason() {
    let updates = Updates::default();
    updates.refuse_install("access denied");
    let session = offered_and_ended(updates).await;
    session.updates.exit(PID);
    session.settle().await;
    let reason = failed(Reason::InstallerNotStarted);
    assert_eq!(
        status(&session).await,
        UpdateStatus {
            latest: Outcome::UpdateFailed(reason.clone()),
            failed: Some(reason)
        }
    );
}

#[tokio::test(start_paused = true)]
async fn an_agent_that_does_not_end_within_60_s_is_the_reason() {
    let session = offered_and_ended(Updates::default()).await;
    session.wait(EXIT_WITHIN + secs(1)).await;
    assert_eq!(
        status(&session).await.failed,
        Some(failed(Reason::AgentNotEnded))
    );
}

#[tokio::test(start_paused = true)]
async fn an_agent_whose_end_cannot_be_watched_is_the_reason() {
    let updates = Updates::default();
    updates.unwatchable(PID);
    updates.offer("1.4.0");
    let (agent, session) = offered_with(updates).await;
    agent.end_for_update("1.4.0", false);
    agent.close();
    session.settle().await;
    assert_eq!(
        status(&session).await.failed,
        Some(failed(Reason::AgentNotWatched))
    );
}

#[tokio::test(start_paused = true)]
async fn a_bundle_that_was_not_exchanged_carries_the_updaters_reason() {
    let updates = Updates::default();
    updates.refuse_exchange("the update could not be installed");
    let session = offered_and_ended(updates).await;
    session.updates.exit(PID);
    session.settle().await;
    assert_eq!(
        status(&session).await.failed,
        Some(failed(Reason::BundleNotExchanged(
            "the update could not be installed".into()
        )))
    );
}

#[tokio::test(start_paused = true)]
async fn a_failed_update_survives_a_failed_check() {
    let updates = Updates::default();
    updates
        .cannot_replace("1.4.0", CANNOT_REPLACE)
        .fail_check("timed out");
    let (_agent, session) = checked_first(updates).await;
    session.wait(CHECK_EVERY + secs(1)).await;
    let status = status(&session).await;
    assert_eq!(status.latest, Outcome::CheckFailed);
    assert_eq!(
        status.failed,
        Some(failed(Reason::CannotReplace(CANNOT_REPLACE.into())))
    );
}

#[tokio::test(start_paused = true)]
async fn a_failed_update_survives_a_check_with_no_entry() {
    let updates = Updates::default();
    updates.cannot_replace("1.4.0", CANNOT_REPLACE).no_entry();
    let (_agent, session) = checked_first(updates).await;
    session.wait(CHECK_EVERY + secs(1)).await;
    let status = status(&session).await;
    assert_eq!(status.latest, Outcome::NoEntry);
    assert!(status.failed.is_some());
}

#[tokio::test(start_paused = true)]
async fn a_failed_update_survives_the_update_verified_again() {
    let updates = Updates::default();
    updates.refuse_install("access denied");
    let session = offered_and_ended(updates).await;
    session.updates.exit(PID);
    session.settle().await;
    session.updates.offer("1.4.0");
    session.wait(CHECK_EVERY + secs(1)).await;
    let status = status(&session).await;
    assert_eq!(
        status.latest,
        Outcome::Waiting {
            version: "1.4.0".into()
        }
    );
    assert_eq!(status.failed, Some(failed(Reason::InstallerNotStarted)));
}

#[tokio::test(start_paused = true)]
async fn a_failed_update_ends_when_a_check_finds_this_version_current() {
    let updates = Updates::default();
    updates.refuse_install("access denied");
    let session = offered_and_ended(updates).await;
    session.updates.exit(PID);
    session.settle().await;
    assert!(status(&session).await.failed.is_some());
    // the next check finds the feed's default: nothing newer
    session.wait(CHECK_EVERY + secs(1)).await;
    assert_eq!(
        status(&session).await,
        UpdateStatus {
            latest: Outcome::UpToDate,
            failed: None
        }
    );
}

#[tokio::test(start_paused = true)]
async fn a_development_build_start_is_not_a_check() {
    let updates = Updates::default();
    updates.up_to_date();
    let session = start_as(World::default(), updates, "0.0.0-dev", Launch::Running);
    session.wait(CHECK_EVERY * 2).await;
    assert_eq!(status(&session).await.latest, Outcome::NotChecked);
}
