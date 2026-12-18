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
//! - `--github-omitted <count>`: the runners the `github` value says it left out for its size.
//! - `--github-feed <unavailable|for-now>`: an agent without the topic, or one with no
//!   room for the subscription.
//! - `--ended <pool>`: the pool whose Open run found its job ended.
//! - `--editor-profile <axpc|axmc>`: include the editor fields of that profile.
//! - `--host <windows|macos>`: the words the window draws, those of a Windows or a Mac
//!   host (default `windows`).
//! - `--golden-macos-vm`: add the golden macOS VM to the snapshot's images, the second
//!   golden VM block a Mac's image card shows.
//! - `--golden-macos-vm-not-used`: the same, as an agent says it when no pool runs on macOS,
//!   which the card draws as Not used.
//! - `--golden-vms <name>=<outcome>,<name>=<outcome>`: the golden VMs the latest build names, each
//!   with its outcome (`building`, `ready`, `failed`, `cancelled` or `not_started`), as an
//!   agent that reports them does; the recorded snapshots predate it.
//! - `--image-verdict <verdict>`: the first image's check verdict, as the agent words it, for
//!   instance the Linux golden VM's `mismatch (golden VM version 1 and image contract 2, CLI
//!   golden VM version 2 and image contract 3)`.
//! - `--leftover <kind>=<name>`: a leftover the stop could not remove, added to the snapshot's;
//!   `container` and `vm` are removed by the next start, and `vm_unconfigured_pool` is a VM of a
//!   pool no longer configured, which Marshal never deletes.
//! - `--labels <pool>=<label,label,...>`: the labels the agent reports for an always-on
//!   pool, which the recorded snapshots predate; repeat it for each pool, and an empty
//!   list is `<pool>=`.
//! - `--app-version <version>`: the app's own version, which the Settings tab names; the
//!   agent of a fixture runs the version its snapshot says.
//! - `--update <state>`: the update state the Updates row shows, the last check being at
//!   03:15 and the next at 04:15: `no-entry`, `failed-signature`, `failed-cannot-replace` or
//!   `failed-not-opened`.
//! - `--stop-reason <code>=<message>`: the reason the stopped agent gives, and
//!   `--resume <waiting|no_gateway>`: the resume the snapshot's `lifecycle` part says, so that
//!   a sleep or network stop can be drawn armed or not.
//! - `--configuration <last-valid|last-valid-pending|json>`: the configuration part the agent
//!   reports: the last valid configuration kept while `config.toml` has a problem, that with
//!   a migration of `config.json` waiting, or `config.json` run after a migration that could
//!   not write the file.
//! - `--agent-offers-editor`: the agent serves the configuration methods, so the
//!   configuration's items, the Settings tab and the banners name Reload config.toml as the step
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
        "failed-signature" => (
            UpdateOutcome::UpdateFailed,
            Some(failure(UpdateFailureReason::SignatureNotVerified)),
        ),
        "failed-not-opened" => (
            UpdateOutcome::UpdateFailed,
            Some(failure(UpdateFailureReason::NewAppNotStarted(
                "the new app could not be started: Permission denied (os error 13)".to_string(),
            ))),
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
fn add_golden_macos_vm(snapshot: &mut Value, not_used: bool) -> Result<(), Failure> {
    let image = if not_used {
        // as the agent words the image when no pool runs on macOS: one line, no warning
        serde_json::json!({
            "name": "golden macOS VM",
            "lines": [{"name": "golden-vm-version", "value": "not used, no macOS pool"}],
            "warnings": []
        })
    } else {
        serde_json::from_str(include_str!(
            "../tests/fixtures/images/golden_macos_vm.json"
        ))?
    };
    snapshot
        .get_mut("images")
        .and_then(Value::as_array_mut)
        .ok_or("the snapshot lists no images")?
        .push(image);
    Ok(())
}

/// sets the golden VMs the snapshot's latest build names, from a `name=outcome,name=outcome`
/// list.
fn set_golden_vms(snapshot: &mut Value, golden_vms: &str) -> Result<(), Failure> {
    let named = golden_vms
        .split(',')
        .map(|entry| {
            let (name, outcome) = entry
                .split_once('=')
                .ok_or("golden VMs are written <name>=<outcome>,<name>=<outcome>")?;
            Ok(serde_json::json!({ "name": name, "outcome": outcome }))
        })
        .collect::<Result<Vec<_>, Failure>>()?;
    snapshot
        .get_mut("agent")
        .and_then(|agent| agent.get_mut("build"))
        .and_then(Value::as_object_mut)
        .ok_or("the snapshot's agent has no latest build")?
        .insert("golden_vms".to_string(), Value::Array(named));
    Ok(())
}

/// sets the check verdict of the snapshot's first image.
fn set_image_verdict(snapshot: &mut Value, verdict: &str) -> Result<(), Failure> {
    let line = snapshot
        .get_mut("images")
        .and_then(Value::as_array_mut)
        .and_then(|images| images.first_mut())
        .and_then(|image| image.get_mut("lines"))
        .and_then(Value::as_array_mut)
        .and_then(|lines| {
            lines
                .iter_mut()
                .find(|line| line["name"] == "image-contract")
        })
        .ok_or("the snapshot's first image has no contract line")?;
    line["value"] = verdict.into();
    Ok(())
}

/// adds the leftover that `kind=name` says to the snapshot's, as the agent lists what a stop could
/// not remove.
fn add_leftover(snapshot: &mut Value, leftover: &str) -> Result<(), Failure> {
    let (kind, name) = leftover
        .split_once('=')
        .ok_or("a leftover is written <kind>=<name>")?;
    let leftovers = snapshot
        .get_mut("leftovers")
        .and_then(Value::as_array_mut)
        .ok_or("the snapshot lists no leftovers")?;
    leftovers.push(serde_json::json!({"kind": kind, "name": name}));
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

/// the configuration part of a snapshot whose agent runs a configuration that is not the
/// file's: the file's problem and the time the agent read what it runs, 03:15, and the
/// migration the case has.
fn set_configuration(snapshot: &mut Value, case: &str) -> Result<(), Failure> {
    let read_at = NOW_MS - 37 * 60_000;
    let (status, source, migration) = match case {
        "last-valid" => ("invalid", "last_valid", None),
        "last-valid-pending" => (
            "invalid",
            "last_valid",
            Some(serde_json::json!({ "state": "pending" })),
        ),
        "json" => (
            "missing",
            "json",
            Some(serde_json::json!({
                "state": "failed",
                "reason": "config.toml was not written: could not create config.toml: access_refused"
            })),
        ),
        other => return Err(format!("unknown configuration {other}").into()),
    };
    let configuration = snapshot
        .get_mut("configuration")
        .and_then(Value::as_object_mut)
        .ok_or("the snapshot has no configuration")?;
    configuration.insert("status".to_string(), status.into());
    // a file that is missing has no problems to name
    let problems = if status == "missing" {
        serde_json::json!([])
    } else {
        serde_json::json!(["pool[1].slots: must be an integer from 1 to 16"])
    };
    configuration.insert("problems".to_string(), problems);
    configuration.insert(
        "in_use".to_string(),
        serde_json::json!({ "source": source, "read_at": read_at }),
    );
    configuration.insert("migration".to_string(), migration.unwrap_or(Value::Null));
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
    let mut omitted_runners: Option<u32> = None;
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
        if flag == "--golden-macos-vm" || flag == "--golden-macos-vm-not-used" {
            add_golden_macos_vm(&mut snapshot, flag == "--golden-macos-vm-not-used")?;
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
            "--golden-vms" => set_golden_vms(&mut snapshot, &value)?,
            "--image-verdict" => set_image_verdict(&mut snapshot, &value)?,
            "--leftover" => add_leftover(&mut snapshot, &value)?,
            "--update" => updates = Some(update(&value)?),
            "--configuration" => set_configuration(&mut snapshot, &value)?,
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
            "--github-omitted" => omitted_runners = Some(value.parse()?),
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
    if let Some(omitted) = omitted_runners {
        let Some(Some(status)) = github.as_mut() else {
            return Err("--github-omitted needs --github with a value file".into());
        };
        status.omitted_runners = omitted;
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
