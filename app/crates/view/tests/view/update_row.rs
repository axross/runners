//! the "Updates" row of the "Marshal" group: each update state in plain words, the
//! failed update beside a later outcome, and the rule that the row raises no chip.

use marshal_cli::agent::snapshot::Snapshot;
use marshal_view::{
    Cause, CheckFailureReason, Clock, Connection, FailedUpdate, Input, MarshalRow, Pending,
    PendingKind, UpdateFailureReason, UpdateInfo, UpdateOutcome, build,
};
use serde_json::json;

use crate::support::{at, clock_at, list, load, now, patched};

const REPORT: &str = "This is a publishing error: report it at github.com/axross/runners/issues.";
const NOTHING_DOWNLOADED: &str = "Nothing is downloaded or installed until you own Marshal.app and can change its folder, for example in ~/Applications, or until you install Marshal again from the disk image.";

/// the latest outcome, with the check at 03:15 and the next at 04:15, `now` being 03:52.
fn info(latest: UpdateOutcome) -> UpdateInfo {
    UpdateInfo {
        latest,
        failed: None,
        checked_ms: Some(at(3, 15, 0)),
        next_check_ms: Some(at(4, 15, 0)),
        agent_cannot_drain: false,
    }
}

fn failure(reason: UpdateFailureReason) -> FailedUpdate {
    FailedUpdate {
        version: "0.4.1".into(),
        reason,
    }
}

fn failed(reason: UpdateFailureReason) -> UpdateInfo {
    UpdateInfo {
        failed: Some(failure(reason)),
        ..info(UpdateOutcome::UpdateFailed)
    }
}

fn waiting() -> UpdateOutcome {
    UpdateOutcome::Waiting {
        version: "0.4.1".into(),
    }
}

fn draining(waiting: u32) -> Snapshot {
    patched("running", |value| {
        value["agent"]["version"] = json!("0.3.2");
        value["agent"]["update"] = json!({
            "version": "0.4.1",
            "waiting": waiting,
            "deadline": at(9, 15, 0),
            "pid": 4242
        });
    })
}

fn running() -> Snapshot {
    patched("running", |value| {
        value["agent"]["version"] = json!("0.3.2")
    })
}

/// the row's lines, in their tones: the first, the low note, then the rest.
fn row_of(updates: &UpdateInfo, snapshot: &Snapshot, clock: Clock) -> MarshalRow {
    let view = build(&Input::new(Connection::Connected, Some(snapshot), clock).updates(updates));
    let tab = &list(&view).settings;
    assert_eq!(tab.marshal.rows[1].term, "Updates");
    tab.marshal.rows[1].clone()
}

fn lines(updates: &UpdateInfo) -> Vec<String> {
    let row = row_of(updates, &running(), now());
    [Some(row.value), row.note]
        .into_iter()
        .flatten()
        .chain(row.after)
        .collect()
}

#[test]
fn without_a_state_the_row_says_not_checked_yet() {
    let view = build(&Input::new(
        Connection::Connected,
        Some(&load("running")),
        now(),
    ));
    let row = &list(&view).settings.marshal.rows[1];
    assert_eq!(row.value, "Not checked yet.");
    assert_eq!((row.note.as_deref(), row.after.len()), (None, 0));
    assert_eq!(
        lines(&info(UpdateOutcome::NotChecked)),
        ["Not checked yet."]
    );
}

#[test]
fn up_to_date_and_no_feed_entry_name_the_time_of_the_check() {
    assert_eq!(
        lines(&info(UpdateOutcome::UpToDate)),
        ["Up to date.", "Last checked today 03:15."]
    );
    assert_eq!(
        lines(&info(UpdateOutcome::NoEntry)),
        [
            "The update feed has no entry for this computer, so Marshal cannot update itself."
                .to_string(),
            format!("{REPORT} Last checked today 03:15.")
        ]
    );
    // a time the session does not know is left out, not guessed
    let unknown = UpdateInfo {
        checked_ms: None,
        ..info(UpdateOutcome::UpToDate)
    };
    assert_eq!(lines(&unknown), ["Up to date."]);
}

#[test]
fn each_failed_check_says_its_reason_its_time_and_when_marshal_tries_again() {
    let again = "Marshal checks again at 04:15.";
    let check = |reason| info(UpdateOutcome::CheckFailed { reason });
    let cases = [
        (
            None,
            "Could not check for updates today 03:15.",
            again.to_string(),
        ),
        (
            Some(CheckFailureReason::FeedUnreachable),
            "Could not check for updates today 03:15: the update feed could not be reached.",
            again.to_string(),
        ),
        (
            Some(CheckFailureReason::FeedContentsInvalid),
            "Could not check for updates today 03:15: the update feed's contents are not valid.",
            format!("{REPORT} {again}"),
        ),
        (
            Some(CheckFailureReason::DownloadAddressRefused),
            "Could not check for updates today 03:15: the feed names a download address Marshal does not take.",
            format!("{REPORT} {again}"),
        ),
        (
            Some(CheckFailureReason::DownloadFailed {
                version: "0.4.1".into(),
            }),
            "Could not download the update to 0.4.1 today 03:15.",
            again.to_string(),
        ),
    ];
    for (reason, first, second) in cases {
        assert_eq!(
            lines(&check(reason.clone())),
            [first.to_string(), second],
            "{reason:?}"
        );
    }
}

#[test]
fn a_verified_update_is_never_read_as_up_to_date() {
    let held = info(waiting());
    assert_eq!(
        lines(&held),
        [
            "Marshal 0.4.1 is downloaded and verified.",
            "It installs once the running jobs have finished."
        ]
    );
    let stuck = UpdateInfo {
        agent_cannot_drain: true,
        ..held.clone()
    };
    assert_eq!(
        lines(&stuck),
        [
            "Marshal 0.4.1 is downloaded and verified.",
            "The agent, version 0.3.2, cannot wait for its runners to finish, so nothing installs while it runs."
        ]
    );
    // an agent that gave no version leaves nothing to name, so the line stays the general one
    let nameless = patched("running", |value| {
        value["agent"].as_object_mut().unwrap().remove("version");
    });
    assert_eq!(
        row_of(&stuck, &nameless, now()).note.as_deref(),
        Some("It installs once the running jobs have finished.")
    );
}

#[test]
fn the_drain_reads_as_the_header_says_it_with_a_full_stop() {
    let held = info(waiting());
    for (waiting, text) in [
        (2, "Updating to 0.4.1: waiting for 2 runners to finish."),
        (1, "Updating to 0.4.1: waiting for 1 runner to finish."),
        (0, "Updating to 0.4.1."),
    ] {
        let snapshot = draining(waiting);
        let row = row_of(&held, &snapshot, now());
        let header = build(&Input::new(Connection::Connected, Some(&snapshot), now()));
        assert_eq!(format!("{}.", list(&header).header.line), text);
        assert_eq!(
            (row.value.as_str(), row.note, row.after.len()),
            (text, None, 0)
        );
    }
    // an agent that drains is not one that cannot, and the drain outranks that line
    let stuck = UpdateInfo {
        agent_cannot_drain: true,
        ..held
    };
    assert_eq!(
        row_of(&stuck, &draining(0), now()).value,
        "Updating to 0.4.1."
    );
}

#[test]
fn the_drain_is_not_shown_while_the_header_shows_a_pending_stop() {
    let snapshot = draining(2);
    let view = build(
        &Input::new(Connection::Connected, Some(&snapshot), now())
            .updates(&info(waiting()))
            .pending(Some(Pending {
                kind: PendingKind::StopAll,
                since_ms: at(3, 51, 0),
            })),
    );
    let row = &list(&view).settings.marshal.rows[1];
    assert_eq!(row.value, "Marshal 0.4.1 is downloaded and verified.");
}

#[test]
fn each_failed_update_says_its_reason_and_when_marshal_tries_again() {
    let again = "Marshal checks again at 04:15.";
    let cases = [
        (
            UpdateFailureReason::SignatureNotVerified,
            "The update to 0.4.1 did not install: its download's signature did not verify.",
            again,
        ),
        (
            UpdateFailureReason::InstallerNotStarted,
            "The update to 0.4.1 did not install: its installer did not start.",
            again,
        ),
        (
            UpdateFailureReason::AgentNotEnded,
            "The update to 0.4.1 did not install: the agent did not end within 60 s, so its installer was not started.",
            again,
        ),
        (
            UpdateFailureReason::AgentNotWatched,
            "The update to 0.4.1 did not install: Marshal could not watch the agent end, so its installer was not started.",
            again,
        ),
        (
            UpdateFailureReason::BundleNotExchanged("the bundle is in use".into()),
            "The update to 0.4.1 did not install: the bundle is in use.",
            again,
        ),
        (
            UpdateFailureReason::CannotReplace(
                "/Applications/Marshal.app belongs to another user, so it cannot be replaced without a password.".into(),
            ),
            "The update to 0.4.1 cannot install, because Marshal cannot replace itself: /Applications/Marshal.app belongs to another user, so it cannot be replaced without a password.",
            NOTHING_DOWNLOADED,
        ),
        (
            UpdateFailureReason::NewAppNotStarted("Access is denied.".into()),
            "The update to 0.4.1 is installed, but Marshal did not open it: Access is denied.",
            "Quit Marshal and open it again to run 0.4.1.",
        ),
    ];
    for (kind, first, second) in cases {
        assert_eq!(lines(&failed(kind.clone())), [first, second], "{kind:?}");
    }
}

#[test]
fn a_reason_keeps_its_case_and_gets_a_full_stop_only_when_it_has_none() {
    let reason =
        |text: &str| lines(&failed(UpdateFailureReason::NewAppNotStarted(text.into())))[0].clone();
    let start = "The update to 0.4.1 is installed, but Marshal did not open it: ";
    assert_eq!(reason("no shell"), format!("{start}no shell."));
    assert_eq!(reason("No shell."), format!("{start}No shell."));
}

#[test]
fn a_recorded_failure_follows_a_later_outcome_as_its_first_line_only() {
    let signature = failure(UpdateFailureReason::SignatureNotVerified);
    let line = "The update to 0.4.1 did not install: its download's signature did not verify.";
    for (latest, first) in [
        (UpdateOutcome::NotChecked, "Not checked yet."),
        (
            UpdateOutcome::NoEntry,
            "The update feed has no entry for this computer, so Marshal cannot update itself.",
        ),
        (
            UpdateOutcome::CheckFailed { reason: None },
            "Could not check for updates today 03:15.",
        ),
        (waiting(), "Marshal 0.4.1 is downloaded and verified."),
    ] {
        let updates = UpdateInfo {
            failed: Some(signature.clone()),
            ..info(latest.clone())
        };
        let row = row_of(&updates, &running(), now());
        assert_eq!(row.value, first, "{latest:?}");
        // the failure's second line, "Marshal checks again at 04:15.", is not repeated
        assert_eq!(row.after, [line], "{latest:?}");
    }
}

#[test]
fn the_appended_failure_line_is_after_the_note_so_it_is_not_in_the_low_tone() {
    let updates = UpdateInfo {
        failed: Some(failure(UpdateFailureReason::InstallerNotStarted)),
        ..info(UpdateOutcome::UpToDate)
    };
    let row = row_of(&updates, &running(), now());
    assert_eq!(row.note.as_deref(), Some("Last checked today 03:15."));
    assert_eq!(
        row.after,
        ["The update to 0.4.1 did not install: its installer did not start."]
    );
    // with no note of its own, the line still follows the value and is no note
    let draining_row = row_of(
        &UpdateInfo {
            failed: updates.failed.clone(),
            ..info(waiting())
        },
        &draining(2),
        now(),
    );
    assert_eq!(draining_row.note, None);
    assert_eq!(draining_row.after.len(), 1);
}

#[test]
fn a_copy_that_cannot_replace_itself_is_not_named_while_an_update_waits_or_drains() {
    let cannot = failure(UpdateFailureReason::CannotReplace(
        "/Applications cannot be changed".into(),
    ));
    let with = |latest| UpdateInfo {
        failed: Some(cannot.clone()),
        ..info(latest)
    };
    let held = row_of(&with(waiting()), &running(), now());
    assert_eq!(held.after, Vec::<String>::new());
    let drain = row_of(&with(waiting()), &draining(2), now());
    assert_eq!(drain.after, Vec::<String>::new());
    assert_eq!(
        drain.value,
        "Updating to 0.4.1: waiting for 2 runners to finish."
    );
    // any other later outcome still names it, in its first line
    let line = "The update to 0.4.1 cannot install, because Marshal cannot replace itself: /Applications cannot be changed.";
    for latest in [
        UpdateOutcome::CheckFailed { reason: None },
        UpdateOutcome::NoEntry,
    ] {
        assert_eq!(row_of(&with(latest), &running(), now()).after, [line]);
    }
}

#[test]
fn the_next_check_across_midnight_names_tomorrow() {
    let late = Clock::new(at(23, 30, 0), 0);
    let updates = UpdateInfo {
        checked_ms: Some(at(23, 30, 0)),
        next_check_ms: Some(at(24, 30, 0)),
        ..info(UpdateOutcome::CheckFailed { reason: None })
    };
    assert_eq!(
        [
            row_of(&updates, &running(), late).value,
            row_of(&updates, &running(), late).note.unwrap()
        ],
        [
            "Could not check for updates today 23:30.",
            "Marshal checks again tomorrow at 00:30."
        ]
    );
}

#[test]
fn a_failed_update_raises_no_chip_and_the_row_is_the_same_whatever_locks_the_settings() {
    let updates = failed(UpdateFailureReason::SignatureNotVerified);
    let lost = Connection::LostContact {
        last_heard_ms: now().now_ms,
        cause: Cause::Dropped,
    };
    let usable = running();
    let invalid = patched("running", |value| {
        value["agent"]["version"] = json!("0.3.2");
        value["configuration"]["status"] = json!("invalid");
    });
    let mut rows = Vec::new();
    for (connection, snapshot) in [
        (Connection::Connected, &usable),
        (lost, &usable),
        (Connection::Quitting, &usable),
        (Connection::Connected, &invalid),
    ] {
        let view =
            build(&Input::new(connection, Some(snapshot), clock_at(3, 52, 0)).updates(&updates));
        let tab = &list(&view).settings;
        // the invalid file raises the chip, and the failed update adds none of its own
        assert_eq!(
            tab.chip.is_some(),
            std::ptr::eq(snapshot, &invalid),
            "{connection:?}"
        );
        rows.push(tab.marshal.rows[1].clone());
    }
    assert!(rows.windows(2).all(|pair| pair[0] == pair[1]));
    assert_eq!(
        rows[0].note.as_deref(),
        Some("Marshal checks again at 04:15.")
    );
}
