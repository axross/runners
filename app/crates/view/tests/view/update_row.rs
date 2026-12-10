//! the "Updates" row of the "Marshal" group: each update state in plain words, the
//! failed update beside a later outcome, and the rule that the row raises no chip.

use marshal_cli::agent::snapshot::Snapshot;
use marshal_view::{
    Cause, CheckFailureReason as Check, Clock, Connection, FailedUpdate, Input, MarshalRow,
    UpdateFailureReason as Reason, UpdateOutcome as Outcome, UpdateState, build,
};
use serde_json::json;

use crate::support::{at, clock_at, list, now, patched};

const REPORT: &str = "This is a publishing error: report it at github.com/axross/runners/issues.";
const AGAIN: &str = "Marshal checks again at 04:15.";
const NOTHING_DOWNLOADED: &str = "Nothing is downloaded or installed until you own Marshal.app and can change its folder, for example in ~/Applications, or until you install Marshal again from the disk image.";
const SIGNATURE: &str =
    "The update to 0.4.1 did not install: its download's signature did not verify.";
const HELD: &str = "Marshal 0.4.1 is downloaded and verified.";

/// the latest outcome, with the check at 03:15 and the next at 04:15, `now` being 03:52.
fn info(latest: Outcome) -> UpdateState {
    UpdateState {
        latest,
        failed: None,
        checked_ms: Some(at(3, 15, 0)),
        next_check_ms: Some(at(4, 15, 0)),
        cannot_drain: None,
    }
}

fn failure(reason: Reason) -> FailedUpdate {
    FailedUpdate {
        version: "0.4.1".into(),
        reason,
    }
}

/// `latest`, with `reason` still recorded as the failed update.
fn then_failed(latest: Outcome, reason: Reason) -> UpdateState {
    UpdateState {
        failed: Some(failure(reason)),
        ..info(latest)
    }
}

fn waiting() -> Outcome {
    Outcome::Waiting {
        version: "0.4.1".into(),
    }
}

/// a running agent, draining for 0.4.1 when `waiting` says for how many runners.
fn agent(waiting: Option<u32>) -> Snapshot {
    patched("running", |value| {
        if let Some(waiting) = waiting {
            value["agent"]["update"] = json!({
                "version": "0.4.1", "waiting": waiting, "deadline": at(9, 15, 0), "pid": 4242
            });
        }
    })
}

fn row_of(updates: &UpdateState, snapshot: &Snapshot, clock: Clock) -> MarshalRow {
    let view = build(&Input::new(Connection::Connected, Some(snapshot), clock).updates(updates));
    let row = list(&view).settings.marshal.rows[1].clone();
    assert_eq!(row.term, "Updates");
    row
}

/// the row's lines: the first, the low note, then those after it.
fn lines(updates: &UpdateState) -> Vec<String> {
    let row = row_of(updates, &agent(None), now());
    [Some(row.value), row.note]
        .into_iter()
        .flatten()
        .chain(row.after)
        .collect()
}

#[test]
fn a_check_not_made_and_a_check_with_no_news_say_so_with_the_time() {
    let view = build(&Input::new(
        Connection::Connected,
        Some(&agent(None)),
        now(),
    ));
    assert_eq!(
        list(&view).settings.marshal.rows[1].value,
        "Not checked yet."
    );
    assert_eq!(
        lines(&info(Outcome::UpToDate)),
        ["Up to date.", "Last checked today 03:15."]
    );
    assert_eq!(
        lines(&info(Outcome::NoEntry)),
        [
            "The update feed has no entry for this computer, so Marshal cannot update itself.",
            &format!("{REPORT} Last checked today 03:15.")
        ]
    );
    // a time the session does not know is left out, not guessed
    let unknown = UpdateState {
        checked_ms: None,
        ..info(Outcome::UpToDate)
    };
    assert_eq!(lines(&unknown), ["Up to date."]);
}

#[test]
fn each_failed_check_says_its_reason_its_time_and_when_marshal_tries_again() {
    let publishing = format!("{REPORT} {AGAIN}");
    let download = Check::DownloadFailed {
        version: "0.4.1".into(),
    };
    let cases = [
        (None, "Could not check for updates today 03:15.", AGAIN),
        (
            Some(Check::FeedUnreachable),
            "Could not check for updates today 03:15: the update feed could not be reached.",
            AGAIN,
        ),
        (
            Some(Check::FeedContentsInvalid),
            "Could not check for updates today 03:15: the update feed's contents are not valid.",
            &publishing,
        ),
        (
            Some(Check::DownloadAddressRefused),
            "Could not check for updates today 03:15: the feed names a download address Marshal does not take.",
            &publishing,
        ),
        (
            Some(download),
            "Could not download the update to 0.4.1 today 03:15.",
            AGAIN,
        ),
    ];
    for (reason, first, second) in cases {
        let latest = Outcome::CheckFailed {
            reason: reason.clone(),
        };
        assert_eq!(lines(&info(latest)), [first, second], "{reason:?}");
    }
}

#[test]
fn a_verified_update_is_never_read_as_up_to_date_and_the_drain_reads_as_the_header() {
    let held = info(waiting());
    assert_eq!(
        lines(&held),
        [HELD, "It installs once the running jobs have finished."]
    );
    let stuck = UpdateState {
        cannot_drain: Some("0.3.2".into()),
        ..held.clone()
    };
    assert_eq!(
        lines(&stuck),
        [
            HELD,
            "The agent, version 0.3.2, cannot wait for its runners to finish, so nothing installs while it runs."
        ]
    );
    for (runners, text) in [
        (
            2,
            "Updating to 0.4.1: waiting for 2\u{a0}runners to finish.",
        ),
        (1, "Updating to 0.4.1: waiting for 1\u{a0}runner to finish."),
        (0, "Updating to 0.4.1."),
    ] {
        let snapshot = agent(Some(runners));
        let header = build(&Input::new(Connection::Connected, Some(&snapshot), now()));
        assert_eq!(format!("{}.", list(&header).header.line), text);
        // whatever the latest outcome is, the row says what the header says
        for latest in [&stuck, &info(Outcome::UpToDate), &info(Outcome::NotChecked)] {
            let row = row_of(latest, &snapshot, now());
            assert_eq!(
                (row.value.as_str(), row.note, row.after.len()),
                (text, None, 0)
            );
        }
    }
}

#[test]
fn the_next_check_across_midnight_reads_tomorrow() {
    let updates = UpdateState {
        checked_ms: Some(at(23, 30, 0)),
        next_check_ms: Some(at(24, 30, 0)),
        ..info(Outcome::CheckFailed { reason: None })
    };
    let row = row_of(&updates, &agent(None), Clock::new(at(23, 40, 0), 0));
    assert_eq!(row.value, "Could not check for updates today 23:30.");
    assert_eq!(
        row.note.as_deref(),
        Some("Marshal checks again tomorrow at 00:30.")
    );
}

#[test]
fn each_failed_update_says_its_reason_and_when_marshal_tries_again() {
    let failed = |reason| then_failed(Outcome::UpdateFailed, reason);
    let installs = [
        (
            Reason::SignatureNotVerified,
            "its download's signature did not verify.",
        ),
        (Reason::InstallerNotStarted, "its installer did not start."),
        (
            Reason::AgentNotEnded,
            "the agent did not end within 60 s, so its installer was not started.",
        ),
        (
            Reason::AgentNotWatched,
            "Marshal could not watch the agent end, so its installer was not started.",
        ),
        (
            Reason::BundleNotExchanged("the bundle is in use".into()),
            "the bundle is in use.",
        ),
        (
            Reason::BundleNotExchanged("Access is denied.".into()),
            "Access is denied.",
        ),
    ];
    for (reason, why) in installs {
        let expected = [
            &format!("The update to 0.4.1 did not install: {why}"),
            AGAIN,
        ];
        assert_eq!(lines(&failed(reason.clone())), expected);
    }
    let cannot = "/Applications/Marshal.app belongs to another user, so it cannot be replaced without a password.";
    let cannot = failed(Reason::CannotReplace(cannot.into()));
    assert_eq!(
        lines(&cannot),
        [
            "The update to 0.4.1 cannot install, because Marshal cannot replace itself: /Applications/Marshal.app belongs to another user, so it cannot be replaced without a password.",
            NOTHING_DOWNLOADED
        ]
    );
    let not_opened = failed(Reason::NewAppNotStarted("no shell".into()));
    assert_eq!(
        lines(&not_opened),
        [
            "The update to 0.4.1 is installed, but Marshal did not open it: no shell.",
            "Quit Marshal and open it again to run 0.4.1."
        ]
    );
}

#[test]
fn a_recorded_failure_follows_a_later_outcome_as_its_first_line_in_the_normal_tone() {
    let latest_first = [
        (Outcome::NotChecked, "Not checked yet."),
        (
            Outcome::NoEntry,
            "The update feed has no entry for this computer, so Marshal cannot update itself.",
        ),
        (
            Outcome::CheckFailed { reason: None },
            "Could not check for updates today 03:15.",
        ),
        (waiting(), HELD),
    ];
    for (latest, first) in latest_first {
        let row = row_of(
            &then_failed(latest.clone(), Reason::SignatureNotVerified),
            &agent(None),
            now(),
        );
        assert_eq!(row.value, first, "{latest:?}");
        assert_eq!(row.after, [SIGNATURE], "{latest:?}");
    }
    // the line is after the note, not the note, so it is not in the low tone
    let up = then_failed(Outcome::UpToDate, Reason::SignatureNotVerified);
    let row = row_of(&up, &agent(None), now());
    assert_eq!(row.note.as_deref(), Some("Last checked today 03:15."));
    assert_eq!(row.after, [SIGNATURE]);
    let held = row_of(
        &then_failed(waiting(), Reason::SignatureNotVerified),
        &agent(Some(2)),
        now(),
    );
    assert_eq!((held.note, held.after.len()), (None, 1));
    let drain = then_failed(Outcome::UpdateFailed, Reason::SignatureNotVerified);
    let row = row_of(&drain, &agent(Some(2)), now());
    assert!(row.value.starts_with("Updating to 0.4.1"));
    assert_eq!(row.after, [SIGNATURE]);
}

#[test]
fn a_copy_that_cannot_replace_itself_is_not_named_while_an_update_waits_or_drains() {
    let reason = Reason::CannotReplace("/Applications cannot be changed".into());
    let held = then_failed(waiting(), reason.clone());
    assert!(row_of(&held, &agent(None), now()).after.is_empty());
    let drain = row_of(&held, &agent(Some(2)), now());
    assert!(drain.after.is_empty());
    assert_eq!(
        drain.value,
        "Updating to 0.4.1: waiting for 2\u{a0}runners to finish."
    );
    let check = then_failed(Outcome::CheckFailed { reason: None }, reason.clone());
    let row = row_of(&check, &agent(Some(2)), now());
    assert!(row.value.starts_with("Updating") && row.after.is_empty());
    let line = "The update to 0.4.1 cannot install, because Marshal cannot replace itself: /Applications cannot be changed.";
    for latest in [Outcome::CheckFailed { reason: None }, Outcome::NoEntry] {
        let row = row_of(&then_failed(latest, reason.clone()), &agent(None), now());
        assert_eq!(row.after, [line]);
    }
}

#[test]
fn a_failed_update_raises_no_chip_and_the_row_is_the_same_whatever_locks_the_settings() {
    let updates = then_failed(Outcome::UpdateFailed, Reason::SignatureNotVerified);
    let lost = Connection::LostContact {
        last_heard_ms: now().now_ms,
        cause: Cause::Dropped,
    };
    let usable = agent(None);
    let invalid = patched("running", |value| {
        value["configuration"]["status"] = json!("invalid");
    });
    let mut rows = Vec::new();
    for (connection, snapshot, chip) in [
        (Connection::Connected, &usable, false),
        (lost, &usable, false),
        (Connection::Quitting, &usable, false),
        // the invalid file raises the chip, and the failed update adds none of its own
        (Connection::Connected, &invalid, true),
    ] {
        let input = Input::new(connection, Some(snapshot), clock_at(3, 52, 0)).updates(&updates);
        let view = build(&input);
        let tab = &list(&view).settings;
        assert_eq!(tab.chip.is_some(), chip, "{connection:?}");
        rows.push(tab.marshal.rows[1].clone());
    }
    assert!(rows.windows(2).all(|pair| pair[0] == pair[1]));
    assert_eq!(rows[0].note.as_deref(), Some(AGAIN));
}
