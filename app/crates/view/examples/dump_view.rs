//! prints the view of a recorded snapshot as JSON, so the web view's pages can be
//! rendered and checked outside the app.
//!
//! `cargo run -p marshal-view --example dump_view -- <fixture.json> [options]`
//!
//! - `--connection <connected|starting|dropped|restart-failed|busy|no-agent|not-answering|lock-held|quitting>`
//!   (default `connected`); the ones that hold no list print without the snapshot unless
//!   `--keep-snapshot` is given.
//! - `--pending <stop-all|start-all|build|stop-build>`
//! - `--editing <owner/name>` and `--removing <owner/name>`: the token forms that are open.
//! - `--result <owner/name>=<saved|removed|not-removed:<why>|not-answered:<save|removal>|too-long|store|store:<detail>|refused:<words>|lost>`
//! - `--settled <count>`: the settled count of the always-on pools' runners up.
//! - `--github <github.json>`: the `github` topic's value the window holds, its
//!   subscription taken at 03:50; `--github none` holds it with no value yet.
//! - `--github-feed <unavailable|for-now>`: an agent without the topic, or one with no
//!   room for the subscription.
//! - `--ended <pool>`: the pool whose Open run found its job ended.
//! - `--editor-profile <axpc|axmc>`: include the editor fields of that profile.
//! - `--host <windows|macos>`: the words the window draws, those of a Windows or a Mac
//!   host (default `windows`).
//! - `--golden-macos-vm`: add the golden macOS VM to the snapshot's images, the second
//!   image line a Mac shows.
//! - `--labels <pool>=<label,label,...>`: the labels the agent reports for an always-on
//!   pool, which the recorded snapshots predate; repeat it for each pool, and an empty
//!   list is `<pool>=`.
//! - `--app-version <version>`: the app's own version, which the Settings tab names; the
//!   agent of a fixture runs the version its snapshot says.
//! - `--update <state>`: the update state the Updates row shows, the last check being at
//!   03:15 and the next at 04:15: `no-entry` or `failed-cannot-replace`.
//! - `--stop-reason <code>=<message>`: the reason the stopped agent gives, and
//!   `--resume <waiting|no_gateway>`: the resume the snapshot's `lifecycle` part says, so that
//!   a sleep or network stop can be drawn armed or not.
//! - `--agent-offers-editor`: the agent serves the configuration methods, so the
//!   footer, the Settings tab and the banners name Reload config.toml as the step
//!   while the runners run, as the window does; without it they name Stop All and
//!   Start All.

use std::collections::BTreeMap;
use std::error::Error;

use marshal_cli::agent::snapshot::Snapshot;
use marshal_cli::github_status::GithubStatus;
use marshal_view::{
    Cause, Clock, Connection, FailedUpdate, GithubFeed, Input, MACOS, NotSaved, Pending,
    PendingKind, TokenResult, TokenUi, UpdateFailureReason, UpdateOutcome, UpdateState, WINDOWS,
    build,
};
use serde_json::Value;

/// 2026-11-04 03:52 UTC, the moment the fixtures' times are written against.
const NOW_MS: u64 = 1_793_750_400_000 + (3 * 60 + 52) * 60_000;

/// 03:50 that day, when the window took the `github` subscription.
const OPENED_MS: u64 = NOW_MS - 2 * 60_000;

type Failure = Box<dyn Error>;

fn connection(name: &str) -> Result<Connection, Failure> {
    let lost = |cause| Connection::LostContact {
        last_heard_ms: NOW_MS,
        cause,
    };
    Ok(match name {
        "connected" => Connection::Connected,
        "starting" => Connection::StartingMarshal,
        "dropped" => lost(Cause::Dropped),
        "restart-failed" => lost(Cause::RestartFailed),
        "busy" => lost(Cause::Busy),
        "no-agent" => Connection::NoAgent,
        "not-answering" => Connection::NotAnswering,
        "lock-held" => Connection::LockHeld,
        "quitting" => Connection::Quitting,
        other => return Err(format!("unknown connection {other}").into()),
    })
}

fn pending(name: &str) -> Result<Pending, Failure> {
    let kind = match name {
        "stop-all" => PendingKind::StopAll,
        "start-all" => PendingKind::StartAll,
        "build" => PendingKind::Build,
        "stop-build" => PendingKind::StopBuild,
        other => return Err(format!("unknown pending action {other}").into()),
    };
    Ok(Pending {
        kind,
        since_ms: NOW_MS,
    })
}

fn result(spec: &str) -> Result<(String, TokenResult), Failure> {
    let (repository, kind) = spec
        .split_once('=')
        .ok_or("a result is written <owner/name>=<kind>")?;
    let (word, detail) = match kind.split_once(':') {
        Some((word, detail)) => (word, Some(detail.to_string())),
        None => (kind, None),
    };
    let result = match word {
        "saved" => TokenResult::Saved {
            started: detail.into_iter().collect(),
        },
        "removed" => TokenResult::Removed,
        "not-removed" => TokenResult::NotRemoved(detail.unwrap_or_default()),
        "not-answered" => TokenResult::NotAnswered {
            removal: detail.as_deref() == Some("removal"),
        },
        "too-long" => TokenResult::NotSaved(NotSaved::TooLong),
        "store" => TokenResult::NotSaved(NotSaved::Store { detail }),
        "refused" => TokenResult::NotSaved(NotSaved::Refused(detail.unwrap_or_default())),
        "lost" => TokenResult::NotSaved(NotSaved::LostContact),
        other => return Err(format!("unknown result {other}").into()),
    };
    Ok((repository.to_string(), result))
}

/// the update state `name` says, for an update to 0.4.1.
fn update(name: &str) -> Result<UpdateState, Failure> {
    let failure = |reason| FailedUpdate {
        version: "0.4.1".to_string(),
        reason,
    };
    let (latest, failed) = match name {
        // the longest row: a feed with no entry, after an update that did not install
        "no-entry" => (
            UpdateOutcome::NoEntry,
            Some(failure(UpdateFailureReason::SignatureNotVerified)),
        ),
        "failed-cannot-replace" => (
            UpdateOutcome::UpdateFailed,
            Some(failure(UpdateFailureReason::CannotReplace(
                "/Users/examplewithalongaccountname/Applications/Marshal.app belongs to another \
                 user, so it cannot be replaced without a password"
                    .to_string(),
            ))),
        ),
        other => return Err(format!("unknown update state {other}").into()),
    };
    Ok(UpdateState {
        latest,
        failed,
        checked_ms: Some(NOW_MS - 37 * 60_000),
        next_check_ms: Some(NOW_MS + 23 * 60_000),
        cannot_drain: None,
    })
}

/// the image the Mac builds for macOS pools, `tests/fixtures/images/golden_macos_vm.json`,
/// which the view's tests read too: the line a Mac shows after its Linux image's.
fn add_golden_macos_vm(snapshot: &mut Value) -> Result<(), Failure> {
    let image = serde_json::from_str(include_str!(
        "../tests/fixtures/images/golden_macos_vm.json"
    ))?;
    snapshot
        .get_mut("images")
        .and_then(Value::as_array_mut)
        .ok_or("the snapshot lists no images")?
        .push(image);
    Ok(())
}

/// sets the `labels` the snapshot's pool `name` reports, from a `label,label` list.
fn set_labels(snapshot: &mut Value, name: &str, labels: &str) -> Result<(), Failure> {
    let pool = snapshot
        .get_mut("pools")
        .and_then(Value::as_array_mut)
        .and_then(|pools| pools.iter_mut().find(|pool| pool["name"] == name))
        .ok_or(format!("the snapshot has no pool {name}"))?;
    // an empty value is an empty list, which an agent reports for a pool with none
    pool["labels"] = labels
        .split(',')
        .filter(|label| !label.is_empty())
        .collect();
    Ok(())
}

/// sets `field` of the snapshot, or of its `parent` object, to `value`.
fn set_field(
    snapshot: &mut Value,
    parent: Option<&str>,
    field: &str,
    value: Value,
) -> Result<(), Failure> {
    let object = match parent {
        Some(parent) => snapshot.get_mut(parent),
        None => Some(snapshot),
    };
    object
        .and_then(Value::as_object_mut)
        .ok_or("the snapshot lacks the object to set")?
        .insert(field.to_string(), value);
    Ok(())
}

fn main() -> Result<(), Failure> {
    let mut arguments = std::env::args().skip(1);
    let path = arguments.next().ok_or("name a fixture file")?;
    let mut snapshot: Value = serde_json::from_str(&std::fs::read_to_string(path)?)?;

    let mut connected = Connection::Connected;
    let mut pending_action = None;
    let mut tokens = TokenUi::default();
    let mut settled = None;
    let mut keep_snapshot = false;
    let mut agent_offers_editor = false;
    let mut results = BTreeMap::new();
    let mut github: Option<Option<GithubStatus>> = None;
    let mut feed_word: Option<String> = None;
    let mut ended = BTreeMap::new();
    let mut editor_profile = None;
    let mut words = WINDOWS;
    let mut app_version = String::new();
    let mut updates = None;
    let mut stop_code = String::from("slept");
    let mut resume = None;
    while let Some(flag) = arguments.next() {
        if flag == "--keep-snapshot" {
            keep_snapshot = true;
            continue;
        }
        if flag == "--agent-offers-editor" {
            agent_offers_editor = true;
            continue;
        }
        if flag == "--golden-macos-vm" {
            add_golden_macos_vm(&mut snapshot)?;
            continue;
        }
        let value = arguments.next().ok_or(format!("{flag} needs a value"))?;
        match flag.as_str() {
            "--app-version" => app_version = value,
            "--labels" => {
                let (name, labels) = value
                    .split_once('=')
                    .ok_or("labels are written <pool>=<label,label>")?;
                set_labels(&mut snapshot, name, labels)?;
            }
            "--update" => updates = Some(update(&value)?),
            "--stop-reason" => {
                let (code, message) = value
                    .split_once('=')
                    .ok_or("a stop reason is written <code>=<message>")?;
                set_field(
                    &mut snapshot,
                    Some("agent"),
                    "reason",
                    serde_json::json!({ "code": code, "message": message }),
                )?;
                stop_code = code.to_string();
            }
            "--resume" if matches!(value.as_str(), "waiting" | "no_gateway") => {
                resume = Some(value);
            }
            "--resume" => return Err(format!("unknown resume {value}").into()),
            "--connection" => connected = connection(&value)?,
            "--pending" => pending_action = Some(pending(&value)?),
            "--editing" => tokens.editing = Some(value),
            "--removing" => tokens.removing = Some(value),
            "--result" => {
                let (repository, outcome) = result(&value)?;
                results.insert(repository, outcome);
            }
            "--settled" => settled = Some(value.parse::<u32>()?),
            "--github" if value == "none" => github = Some(None),
            "--github" => {
                github = Some(Some(serde_json::from_str(&std::fs::read_to_string(
                    &value,
                )?)?));
            }
            "--github-feed" => feed_word = Some(value),
            "--ended" => {
                ended.insert(value, NOW_MS);
            }
            "--host" => {
                words = match value.as_str() {
                    "windows" => WINDOWS,
                    "macos" => MACOS,
                    other => return Err(format!("unknown host {other}").into()),
                };
            }
            "--editor-profile" => {
                editor_profile = Some(match value.as_str() {
                    "axpc" => marshal_cli::profile::Profile::Axpc,
                    "axmc" => marshal_cli::profile::Profile::Axmc,
                    other => return Err(format!("unknown editor profile {other}").into()),
                });
            }
            other => return Err(format!("unknown option {other}").into()),
        }
    }
    if let Some(resume) = resume {
        set_field(
            &mut snapshot,
            None,
            "lifecycle",
            serde_json::json!({ "resume": resume, "resume_cause": stop_code }),
        )?;
    }
    tokens.results = results;
    let snapshot: Snapshot = serde_json::from_value(snapshot)?;

    let holds_list = matches!(
        connected,
        Connection::Connected | Connection::LostContact { .. }
    );
    let shown = (holds_list || keep_snapshot).then_some(&snapshot);
    let mut input = Input::new(connected, shown, Clock::new(NOW_MS, 0))
        .pending(pending_action)
        .words(words)
        .editor(agent_offers_editor)
        .app_version(&app_version)
        .tokens(&tokens)
        .ended_jobs(&ended);
    if let Some(updates) = &updates {
        input = input.updates(updates);
    }
    input = match (feed_word.as_deref(), &github) {
        (Some("unavailable"), _) => input.github(GithubFeed::Unavailable),
        (Some("for-now"), _) => input.github(GithubFeed::UnavailableForNow),
        (Some(other), _) => return Err(format!("unknown github feed {other}").into()),
        (None, Some(status)) => input.github(GithubFeed::Live {
            opened_ms: OPENED_MS,
            status: status.as_ref(),
        }),
        (None, None) => input,
    };
    if let Some(count) = settled {
        input = input.settled(count);
    }
    let mut view = build(&input);
    if let Some(profile) = editor_profile {
        view.window.editor = Some(marshal_view::editor_access(profile, connected, shown));
    }
    println!("{}", serde_json::to_string_pretty(&view)?);
    Ok(())
}
