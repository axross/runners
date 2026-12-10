//! what the session knows of the update after each check and each install: the five
//! outcomes of a check, the reasons a check failed, the reason an update failed to install,
//! a signature that does not verify among them, and the failed update that stays until an
//! update installs or a check finds this version current.

use marshal_cli::agent::Launch;
use marshal_session::{
    AgentInfo, CHECK_EVERY, CheckFailureReason, EXIT_WITHIN, Ended, FailedUpdate,
    UpdateFailureReason, UpdateOutcome, UpdateStatus,
};

use crate::support::{
    Agent, Answer, PID, Running, Updates, World, connected_with, fixture, secs, start_as,
};

const CANNOT_REPLACE: &str = "/Applications cannot be changed: Permission denied (os error 13)";
const CHECK_FAILED_LINE: &str =
    "WARNING: The update check failed: timed out. The next check is in an hour.";

async fn status(session: &Running) -> UpdateStatus {
    session.handle.update_status().await.unwrap()
}

fn failed(reason: UpdateFailureReason) -> FailedUpdate {
    FailedUpdate {
        version: "1.4.0".into(),
        reason,
    }
}

/// an app at 1.3.0 whose first check is what `updates` says, with a running agent that
/// drains.
async fn checked_first(updates: Updates) -> (Agent, Running) {
    updates.process(PID);
    connected_with(updates).await
}

/// as `checked_first` for an offered update, with the agent ending for it and closing, so
/// that the wait for the agent's process has begun.
async fn offered_and_ended(updates: Updates) -> Running {
    updates.offer("1.4.0");
    let (agent, session) = checked_first(updates).await;
    agent.end_for_update("1.4.0", false);
    agent.close();
    session
}

#[tokio::test(start_paused = true)]
async fn a_feed_with_nothing_newer_is_up_to_date() {
    let updates = Updates::default();
    updates.up_to_date();
    let (_agent, session) = checked_first(updates).await;
    assert_eq!(status(&session).await.latest, UpdateOutcome::UpToDate);
}

#[tokio::test(start_paused = true)]
async fn a_verified_update_is_waiting_with_its_version() {
    let updates = Updates::default();
    updates.offer("1.4.0");
    let (_agent, session) = checked_first(updates).await;
    assert_eq!(
        status(&session).await,
        UpdateStatus {
            latest: UpdateOutcome::Waiting {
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
            latest: UpdateOutcome::CheckFailed { reason: None },
            failed: None
        }
    );
}

#[tokio::test(start_paused = true)]
async fn each_reason_of_a_failed_check_reaches_the_status_as_that_reason() {
    let reasons = [
        CheckFailureReason::FeedUnreachable,
        CheckFailureReason::FeedContentsInvalid,
        CheckFailureReason::DownloadAddressRefused,
        CheckFailureReason::DownloadFailed {
            version: "1.4.0".into(),
        },
    ];
    for reason in reasons {
        let updates = Updates::default();
        updates.fail_check_because("timed out", reason.clone());
        let (_agent, session) = checked_first(updates).await;
        assert_eq!(
            status(&session).await,
            UpdateStatus {
                latest: UpdateOutcome::CheckFailed {
                    reason: Some(reason)
                },
                failed: None
            }
        );
    }
}

#[tokio::test(start_paused = true)]
async fn a_failed_check_with_no_reason_does_not_keep_the_reason_of_the_check_before() {
    let updates = Updates::default();
    updates
        .fail_check_because("unreachable", CheckFailureReason::FeedUnreachable)
        .fail_check("timed out");
    let (_agent, session) = checked_first(updates).await;
    session.wait(CHECK_EVERY + secs(1)).await;
    assert_eq!(
        status(&session).await.latest,
        UpdateOutcome::CheckFailed { reason: None }
    );
}

#[tokio::test(start_paused = true)]
async fn a_signature_that_does_not_verify_is_a_failed_update_and_no_failed_check() {
    let updates = Updates::default();
    updates.not_verified("1.4.0", "verification failed");
    let (_agent, session) = checked_first(updates).await;
    assert_eq!(
        status(&session).await,
        UpdateStatus {
            latest: UpdateOutcome::UpdateFailed,
            failed: Some(failed(UpdateFailureReason::SignatureNotVerified))
        }
    );
}

#[tokio::test(start_paused = true)]
async fn a_failed_update_for_its_signature_stays_until_a_check_finds_this_version_current() {
    let updates = Updates::default();
    updates
        .not_verified("1.4.0", "verification failed")
        .fail_check_because("unreachable", CheckFailureReason::FeedUnreachable);
    let (_agent, session) = checked_first(updates).await;
    session.wait(CHECK_EVERY + secs(1)).await;
    let status_now = status(&session).await;
    assert_eq!(
        status_now.latest,
        UpdateOutcome::CheckFailed {
            reason: Some(CheckFailureReason::FeedUnreachable)
        }
    );
    assert_eq!(
        status_now.failed,
        Some(failed(UpdateFailureReason::SignatureNotVerified))
    );
    // the next check finds the feed's default: nothing newer
    session.wait(CHECK_EVERY + secs(1)).await;
    assert_eq!(
        status(&session).await,
        UpdateStatus {
            latest: UpdateOutcome::UpToDate,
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
            latest: UpdateOutcome::NoEntry,
            failed: None
        }
    );
}

#[tokio::test(start_paused = true)]
async fn a_copy_that_cannot_replace_itself_is_a_failed_update_with_its_reason() {
    let updates = Updates::default();
    updates.cannot_replace("1.4.0", CANNOT_REPLACE);
    let (_agent, session) = checked_first(updates).await;
    let reason = failed(UpdateFailureReason::CannotReplace(CANNOT_REPLACE.into()));
    assert_eq!(
        status(&session).await,
        UpdateStatus {
            latest: UpdateOutcome::UpdateFailed,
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
    let reason = failed(UpdateFailureReason::InstallerNotStarted);
    assert_eq!(
        status(&session).await,
        UpdateStatus {
            latest: UpdateOutcome::UpdateFailed,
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
        Some(failed(UpdateFailureReason::AgentNotEnded))
    );
}

#[tokio::test(start_paused = true)]
async fn an_agent_whose_end_cannot_be_watched_is_the_reason() {
    let updates = Updates::default();
    updates.unwatchable(PID);
    updates.offer("1.4.0");
    let (agent, session) = connected_with(updates).await;
    agent.end_for_update("1.4.0", false);
    agent.close();
    session.settle().await;
    assert_eq!(
        status(&session).await.failed,
        Some(failed(UpdateFailureReason::AgentNotWatched))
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
        Some(failed(UpdateFailureReason::BundleNotExchanged(
            "the update could not be installed".into()
        )))
    );
}

#[tokio::test(start_paused = true)]
async fn a_new_app_that_was_not_started_is_not_a_bundle_that_was_not_exchanged() {
    let updates = Updates::default();
    updates.refuse_relaunch("the new app could not be started: no shell");
    let session = offered_and_ended(updates).await;
    session.updates.exit(PID);
    session.settle().await;
    assert_eq!(
        status(&session).await.failed,
        Some(failed(UpdateFailureReason::NewAppNotStarted(
            "the new app could not be started: no shell".into()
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
    assert_eq!(status.latest, UpdateOutcome::CheckFailed { reason: None });
    assert_eq!(
        status.failed,
        Some(failed(UpdateFailureReason::CannotReplace(
            CANNOT_REPLACE.into()
        )))
    );
}

#[tokio::test(start_paused = true)]
async fn a_failed_update_survives_a_check_with_no_entry() {
    let updates = Updates::default();
    updates.cannot_replace("1.4.0", CANNOT_REPLACE).no_entry();
    let (_agent, session) = checked_first(updates).await;
    session.wait(CHECK_EVERY + secs(1)).await;
    let status = status(&session).await;
    assert_eq!(status.latest, UpdateOutcome::NoEntry);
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
        UpdateOutcome::Waiting {
            version: "1.4.0".into()
        }
    );
    assert_eq!(
        status.failed,
        Some(failed(UpdateFailureReason::InstallerNotStarted))
    );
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
            latest: UpdateOutcome::UpToDate,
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
    assert_eq!(
        status(&session).await,
        UpdateStatus {
            latest: UpdateOutcome::NotChecked,
            failed: None
        }
    );
}

#[tokio::test(start_paused = true)]
async fn an_older_agent_that_does_not_exit_in_time_is_no_failed_update() {
    let (agent, connected) = Agent::reporting(AgentInfo {
        version: "1.2.0".into(),
        drains: true,
        edits: true,
    });
    agent.answer_pid(PID);
    let world = World::default();
    world.then(Answer::Agent(connected));
    let updates = Updates::default();
    updates.process(PID);
    let session = start_as(world, updates, "1.3.0", Launch::Running);
    agent.push(fixture("running"));
    session.settle().await;
    agent.end_for_update("1.3.0", false);
    agent.close();
    session.wait(EXIT_WITHIN + secs(1)).await;
    assert_eq!(
        session.world.started(),
        [Launch::Running],
        "the wait timed out, and the agent is started as after any drop"
    );
    assert_eq!(status(&session).await.failed, None);
}

#[tokio::test(start_paused = true)]
async fn an_update_that_installs_ends_the_session_that_holds_the_failed_update() {
    let session = offered_and_ended(Updates::default()).await;
    let (second, connected) = Agent::new();
    second.answer_pid(PID);
    session.world.up_after_start(Answer::Agent(connected));
    // the agent's process stays, so the update fails; the app starts the agent again
    session.wait(EXIT_WITHIN + secs(1)).await;
    second.push(fixture("running"));
    session.settle().await;
    assert_eq!(
        status(&session).await.failed,
        Some(failed(UpdateFailureReason::AgentNotEnded))
    );
    // a check verifies the update again, which does not end the failed update
    session.updates.offer("1.4.0");
    session.wait(CHECK_EVERY + secs(1)).await;
    assert_eq!(
        status(&session).await.latest,
        UpdateOutcome::Waiting {
            version: "1.4.0".into()
        }
    );
    assert!(status(&session).await.failed.is_some());
    // this time the agent's process exits and the installer starts, which ends the app
    second.end_for_update("1.4.0", false);
    second.close();
    session.updates.exit(PID);
    session.settle().await;
    assert_eq!(session.updates.installed(), ["1.4.0"]);
    let handle = session.handle.clone();
    assert_eq!(session.ended().await, Ended::Installing("1.4.0".into()));
    assert!(
        handle.update_status().await.is_err(),
        "the status cannot be read once the session has ended"
    );
}

enum Mishap {
    Check,
    SlowAgent,
    UnwatchedAgent,
    Installer(fn(&Updates, &str)),
}

/// the lines the session logs after one way an update goes wrong.
async fn logged_after(failure: Mishap) -> Vec<String> {
    match failure {
        Mishap::Check => {
            let updates = Updates::default();
            updates.fail_check("timed out");
            let (_agent, session) = checked_first(updates).await;
            session.log.lines()
        }
        Mishap::SlowAgent => {
            let session = offered_and_ended(Updates::default()).await;
            session.wait(EXIT_WITHIN + secs(1)).await;
            session.log.lines()
        }
        Mishap::UnwatchedAgent => {
            let updates = Updates::default();
            updates.unwatchable(PID);
            updates.offer("1.4.0");
            let (agent, session) = connected_with(updates).await;
            agent.end_for_update("1.4.0", false);
            agent.close();
            session.settle().await;
            session.log.lines()
        }
        Mishap::Installer(refuse) => {
            let updates = Updates::default();
            refuse(&updates, "access denied");
            let session = offered_and_ended(updates).await;
            session.updates.exit(PID);
            session.settle().await;
            session.log.lines()
        }
    }
}

#[tokio::test(start_paused = true)]
async fn a_reason_or_a_signature_changes_nothing_the_failed_check_logs() {
    for fail in [
        |updates: &Updates| {
            updates.fail_check_because("timed out", CheckFailureReason::FeedUnreachable);
        },
        |updates: &Updates| {
            updates.not_verified("1.4.0", "timed out");
        },
    ] {
        let updates = Updates::default();
        fail(&updates);
        let (_agent, session) = checked_first(updates).await;
        let lines = session.log.lines();
        assert_eq!(
            lines
                .iter()
                .filter(|logged| *logged == CHECK_FAILED_LINE)
                .count(),
            1,
            "{lines:?}"
        );
    }
}

#[tokio::test(start_paused = true)]
async fn each_failure_is_logged_as_a_warning_in_its_own_words() {
    let cases = [
        (
            "a failed check, with the next check in an hour",
            Mishap::Check,
            CHECK_FAILED_LINE,
        ),
        (
            "an agent that does not exit in time, with the 60 s",
            Mishap::SlowAgent,
            "WARNING: The agent's process did not exit within 60 s, so nothing installs.",
        ),
        (
            "an agent whose end cannot be watched",
            Mishap::UnwatchedAgent,
            "WARNING: The agent's process was not watched, so the app cannot tell it exited and nothing installs.",
        ),
        (
            "an installer that does not start",
            Mishap::Installer(Updates::refuse_install),
            "WARNING: The update's installer did not start: access denied",
        ),
        (
            "a bundle that is not exchanged",
            Mishap::Installer(Updates::refuse_exchange),
            "WARNING: The update's installer did not start: access denied",
        ),
        (
            "a new app that is not started",
            Mishap::Installer(Updates::refuse_relaunch),
            "WARNING: The update's installer did not start: access denied",
        ),
    ];
    for (case, failure, line) in cases {
        let lines = logged_after(failure).await;
        let count = lines.iter().filter(|logged| *logged == line).count();
        assert_eq!(count, 1, "{case}: {lines:?}");
    }
}

/// the "Updates" row of the Settings tab, as the window last showed it: its lines.
fn updates_row(session: &Running) -> Vec<String> {
    let view = session.screen.view();
    let row = view.list().unwrap().settings.marshal.rows[1].clone();
    assert_eq!(row.term, "Updates");
    [Some(row.value), row.note].into_iter().flatten().collect()
}

#[tokio::test(start_paused = true)]
async fn the_window_shows_each_check_with_its_time_and_the_next_one() {
    let updates = Updates::default();
    updates.fail_check_because("unreachable", CheckFailureReason::FeedUnreachable);
    let (_agent, session) = checked_first(updates).await;
    assert_eq!(
        updates_row(&session),
        [
            "Could not check for updates today 03:52: the update feed could not be reached.",
            "Marshal checks again at 04:52."
        ]
    );
    // the time is the schedule's, so it does not move as the minutes pass
    session.wait(secs(20 * 60)).await;
    assert_eq!(updates_row(&session)[1], "Marshal checks again at 04:52.");
    session.wait(CHECK_EVERY).await;
    assert_eq!(
        updates_row(&session),
        ["Up to date.", "Last checked today 04:52."]
    );
}

#[tokio::test(start_paused = true)]
async fn a_check_is_dated_when_it_began_and_the_row_keeps_the_last_one_until_it_finishes() {
    let updates = Updates::default();
    updates.fail_check_because("unreachable", CheckFailureReason::FeedUnreachable);
    let (_agent, session) = checked_first(updates.clone()).await;
    updates.hold_checks(secs(5 * 60));
    session.wait(CHECK_EVERY).await;
    session.settle().await;
    assert_eq!(
        updates_row(&session)[0],
        "Could not check for updates today 03:52: the update feed could not be reached."
    );
    session.wait(secs(5 * 60)).await;
    session.settle().await;
    assert_eq!(
        updates_row(&session),
        ["Up to date.", "Last checked today 04:52."]
    );
}

#[tokio::test(start_paused = true)]
async fn the_window_shows_a_failed_update_with_the_wait_the_session_used() {
    let session = offered_and_ended(Updates::default()).await;
    session.wait(EXIT_WITHIN + secs(1)).await;
    assert_eq!(
        updates_row(&session),
        [
            format!(
                "The update to 1.4.0 did not install: the agent did not end within {} s, so its installer was not started.",
                EXIT_WITHIN.as_secs()
            ),
            "Marshal checks again at 04:53.".to_string()
        ]
    );
}

#[tokio::test(start_paused = true)]
async fn the_window_names_an_agent_that_cannot_drain_by_the_version_it_said_at_the_handshake() {
    let (agent, connected) = Agent::reporting(AgentInfo {
        version: "0.3.2".into(),
        drains: false,
        edits: true,
    });
    let world = World::default();
    world.then(Answer::Agent(connected));
    let updates = Updates::default();
    updates.offer("1.4.0");
    let session = start_as(world, updates, "1.3.0", Launch::Running);
    // the snapshot's agent runs another version than the one it said in its handshake
    agent.push(fixture("running"));
    session.settle().await;
    assert_eq!(
        updates_row(&session),
        [
            "Marshal 1.4.0 is downloaded and verified.",
            "The agent, version 0.3.2, cannot wait for its runners to finish, so nothing installs while it runs."
        ]
    );
    agent.close();
    session.settle().await;
    assert_eq!(
        updates_row(&session)[1],
        "It installs once the running jobs have finished."
    );
}
