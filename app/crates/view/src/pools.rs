//! each pool as a card: its state, its runners, its diagnostics, and what its
//! repository's token needs.

use marshal_cli::agent::snapshot::{OnDemandInfo, PoolInfo, RunnerInfo, RunnerState};
use marshal_cli::github_status::clean;
use serde::{Serialize, Serializer};

use crate::control::Control;
use crate::diagnostics::{Diagnostics, section};
use crate::github::{self, GithubNote, OpenRun};
use crate::host::HostWords;
use crate::state::{Context, Resident};
use crate::text::{humanised, plain};
use crate::tokens::{TokenOwner, pool_note, token_owners};
use crate::view::Attention;

/// the mark that goes with a state's words; the state is always written out too.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Mark {
    /// up: a check.
    Check,
    /// registering: a ring.
    Ring,
    /// backing off, or held: the history mark, as both try again later.
    History,
    Stop,
    /// a skipped pool's flag.
    Flag,
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RunnerRow {
    pub slot: u32,
    /// "Runner 1".
    pub name: String,
    /// "Container running", "Registering", "Backing off", "Held", or for a state this
    /// reader does not know, the runner's own reason.
    pub state: String,
    /// removed while the list is the last one heard.
    pub mark: Option<Mark>,
    /// the container's name, while there is one.
    pub container: Option<String>,
    /// "since 03:15".
    pub since: Option<String>,
    /// why a runner backs off or is held, in the agent's words.
    pub detail: Option<String>,
    /// "GitHub: idle", while the window shows GitHub status for the runner.
    pub github: Option<String>,
    /// "checked 03:41", while the GitHub state is the last known, not a fresh one.
    pub github_checked: Option<String>,
    /// the job a busy runner runs: "CI · test (ubuntu-latest)".
    pub job: Option<String>,
    pub open_run: Option<OpenRun>,
    /// what Narrator reads: the pool, the runner, its state and its GitHub state.
    pub label: String,
}

/// what an always-on card says before its labels, in the low tone.
const LABELS_LEAD: &str = "Labels: ";

/// what an always-on card says of an agent that does not report its labels, as the footer
/// says of one that does not report GitHub status.
const LABELS_UNAVAILABLE: &str = "Labels unavailable: the running agent does not report them.";

/// the labels a pool's runners register with, as the agent reports them. The page receives
/// the words composed, through this type's serialization: a `lead` and the `items` after
/// it, each label with its comma attached.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PoolLabels {
    /// in the order the agent reports them: the platform's, then the routing label or
    /// the pool's own.
    Reported(Vec<String>),
    /// the snapshot has none for the pool, as one from an agent that does not report them.
    NotReported,
}

/// the words of the labels line, split where the page's tones and breaks differ.
#[derive(Serialize)]
struct LabelsLine {
    /// "Labels: ", or the whole sentence of an agent that does not report them.
    lead: &'static str,
    /// "self-hosted,", "linux,", ..., "axpc": each is kept whole when the line wraps, and
    /// the page draws one space between them.
    items: Vec<String>,
}

impl PoolLabels {
    fn words(&self) -> LabelsLine {
        match self {
            Self::Reported(labels) if labels.is_empty() => LabelsLine {
                lead: LABELS_LEAD,
                items: vec!["none".to_string()],
            },
            Self::Reported(labels) => LabelsLine {
                lead: LABELS_LEAD,
                items: labels
                    .iter()
                    .enumerate()
                    .map(|(at, label)| {
                        if at + 1 < labels.len() {
                            format!("{label},")
                        } else {
                            label.clone()
                        }
                    })
                    .collect(),
            },
            Self::NotReported => LabelsLine {
                lead: LABELS_UNAVAILABLE,
                items: Vec::new(),
            },
        }
    }
}

impl Serialize for PoolLabels {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.words().serialize(serializer)
    }
}

/// listener health stays visible without the subscribed demand statistics.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OnDemand {
    pub line: String,
    pub detail: Option<String>,
    #[serde(skip)]
    pub attention: Option<Attention>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PoolCard {
    pub name: String,
    pub repository: String,
    pub organization: Option<String>,
    pub runner_group: Option<String>,
    /// "Running", "Skipped", "Waiting for Docker".
    pub state: String,
    pub mark: Option<Mark>,
    /// "2 of 2 up".
    pub count: String,
    /// "diagnostics on".
    pub tags: Vec<String>,
    /// "from 03:52", while the list is the last one heard.
    pub from: Option<String>,
    /// the whole line as the boards write it: "Running · 1 of 2 up · diagnostics on".
    pub line: String,
    pub on_demand: Option<OnDemand>,
    /// the labels of an always-on pool, reported or marked as not reported; none for an
    /// on-demand pool, which registers under its scale set's name alone.
    pub labels: Option<PoolLabels>,
    /// why the pool is skipped, or what its repository's token needs.
    pub note: Option<String>,
    /// Set Token or Replace Token, which opens the Tokens tab on the repository's row.
    pub pill: Option<Control>,
    /// what GitHub status says of the pool: hidden or unreadable job names, a repository
    /// GitHub cannot answer for, a job that has ended.
    pub github_notes: Vec<GithubNote>,
    pub runners: Vec<RunnerRow>,
    pub diagnostics: Option<Diagnostics>,
}

/// refusal and cleanup details are plain text, never a service response or credential.
/// the agent words its reason with the status or host it found, as in "rejected by GitHub
/// (403)", so the status or host is added only when the reason does not already say it.
fn listener_detail(info: &OnDemandInfo) -> Option<String> {
    let mut parts = Vec::new();
    let reason = info.reason.as_deref().map(plain);
    if let Some(reason) = &reason {
        parts.push(clean::cut(reason, clean::MESSAGE_CHARS));
    }
    let said = |text: &str| {
        reason
            .as_deref()
            .is_some_and(|reason| reason.contains(text))
    };
    if let Some(status) = info.status
        && !said(&format!("({status})"))
        && !said(&format!("HTTP {status}"))
    {
        parts.push(format!("HTTP {status}"));
    }
    if let Some(host) = &info.refused_host {
        let host = clean::name(&plain(host));
        if !said(&host) {
            parts.push(format!("Refused host: {host}"));
        }
    }
    if let Some(kind) = &info.store_error_kind {
        parts.push(format!("Token store: {}", clean::name(&plain(kind))));
    }
    if let Some(code) = info.store_error_code {
        parts.push(format!("code {code}"));
    }
    if info.cleanup_incomplete {
        parts.push("Cleanup incomplete".to_string());
        parts.extend(info.registrations.iter().map(|registration| {
            let name = clean::name(&plain(&registration.name));
            let runner = format!("Runner {}: {name}", registration.slot);
            match registration.runner_id {
                Some(id) => format!("{runner} (GitHub ID {id})"),
                None => runner,
            }
        }));
    }
    (!parts.is_empty()).then(|| parts.join(" · "))
}

/// listener announcements exclude demand so a statistics update does not repeat them.
fn on_demand(context: &Context<'_>, pool: &PoolInfo) -> Option<OnDemand> {
    let info = pool.on_demand.as_ref()?;
    let state = match info.state.as_str() {
        "listening" => "Listening".to_string(),
        "another_listener" => "Another listener".to_string(),
        "rejected" => "Rejected".to_string(),
        "store_error" => "Token store error".to_string(),
        "backing_off" => "Backing off".to_string(),
        "stopped" => "Stopped".to_string(),
        other => format!(
            "Unknown listener state: {}",
            humanised(&clean::name(&plain(other)))
        ),
    };
    let name = clean::name(&plain(&info.name));
    let mut line = format!("On demand · {name} · {state}");
    let detail = listener_detail(info);
    let announcement = match &detail {
        Some(detail) => format!("Pool {}: {line} · {detail}", plain(&pool.name)),
        None => format!("Pool {}: {line}", plain(&pool.name)),
    };
    if let Some(assigned) = github::assigned(context, pool) {
        line.push_str(&format!(" · {assigned} assigned"));
    }
    Some(OnDemand {
        line,
        attention: (!context.is_stale()).then(|| Attention {
            key: format!(
                "listener:{}:{}:{name}:{state}:{}",
                plain(&pool.name),
                plain(&pool.repository),
                detail.as_deref().unwrap_or_default()
            ),
            text: announcement,
        }),
        detail,
    })
}

fn pool_state(pool: &PoolInfo, words: &HostWords) -> (String, Option<Mark>) {
    let every_runner_backs_off = !pool.runners.is_empty()
        && pool
            .runners
            .iter()
            .all(|runner| runner.kind() == RunnerState::BackingOff);
    match pool.state.as_str() {
        "waiting_for_docker" => (words.waiting.to_string(), None),
        "preparing" => ("Starting".to_string(), None),
        "running" if every_runner_backs_off => ("Backing off".to_string(), Some(Mark::History)),
        "running" => ("Running".to_string(), None),
        "skipped" => ("Skipped".to_string(), Some(Mark::Flag)),
        // a pool that was skipped keeps its reason while it is listed stopped
        "stopped" if pool.reason.is_some() => ("Skipped".to_string(), Some(Mark::Flag)),
        "stopped" => ("Stopped".to_string(), None),
        other => (humanised(&plain(other)), None),
    }
}

fn runner_row(context: &Context<'_>, pool: &PoolInfo, runner: &RunnerInfo) -> RunnerRow {
    let saving = runner.workload.as_deref().is_some_and(|name| {
        pool.diagnostics.as_ref().is_some_and(|info| {
            info.containers
                .iter()
                .any(|container| container.name == name && container.state == "finalising")
        })
    });
    let (state, mark) = match runner.kind() {
        RunnerState::Running if saving => ("Saving diagnostics".to_string(), Mark::Check),
        RunnerState::Running => (
            format!(
                "{} running",
                crate::text::capitalised(context.input.words.workload)
            ),
            Mark::Check,
        ),
        RunnerState::Registering => ("Registering".to_string(), Mark::Ring),
        RunnerState::BackingOff => ("Backing off".to_string(), Mark::History),
        RunnerState::Held => ("Held".to_string(), Mark::History),
        RunnerState::Stopped => ("Stopped".to_string(), Mark::Stop),
        RunnerState::WaitingForVmLimit => {
            ("Waiting for the macOS VM limit".to_string(), Mark::Ring)
        }
        RunnerState::WaitingForVmDeletion => (
            runner.workload.as_deref().map_or_else(
                || "Waiting for a VM's deletion".to_string(),
                |name| format!("Waiting for the deletion of VM {}", plain(name)),
            ),
            Mark::Ring,
        ),
        RunnerState::Unknown(word) => (
            runner
                .unknown_state_text()
                .map_or_else(|| humanised(&plain(&word)), plain),
            Mark::Unknown,
        ),
        _ => (humanised(&plain(&runner.state)), Mark::Unknown),
    };
    let known = !matches!(runner.kind(), RunnerState::Unknown(_));
    let name = format!("Runner {}", runner.slot);
    let lowered = state.chars().next().map_or_else(String::new, |first| {
        first.to_lowercase().chain(state.chars().skip(1)).collect()
    });
    let github = github::runner(context, pool, runner);
    let mut label = format!("{}, {name}, {lowered}", plain(&pool.name));
    if let Some(github) = &github {
        label.push_str(&format!(", {}", github.state));
    }
    RunnerRow {
        slot: runner.slot,
        label,
        github: github.as_ref().map(|github| github.state.clone()),
        github_checked: github.as_ref().and_then(|github| github.checked.clone()),
        job: github.as_ref().and_then(|github| github.job.clone()),
        open_run: github.and_then(|github| github.open_run),
        name,
        mark: (!context.is_stale()).then_some(mark),
        container: runner.workload.as_deref().map(plain),
        since: (runner.kind() != RunnerState::Stopped)
            .then(|| format!("since {}", context.input.clock.when(runner.since))),
        detail: known.then(|| runner.reason.as_deref().map(plain)).flatten(),
        state,
    }
}

/// reported labels are trusted, so an always-on pool that still carries its old listener's
/// on-demand block keeps them; without any, an on-demand block marks an on-demand pool.
fn labels(pool: &PoolInfo) -> Option<PoolLabels> {
    match (&pool.labels, &pool.on_demand) {
        (Some(labels), _) => Some(PoolLabels::Reported(
            labels.iter().map(|label| plain(label)).collect(),
        )),
        (None, Some(_)) => None,
        (None, None) => Some(PoolLabels::NotReported),
    }
}

fn card(context: &Context<'_>, repositories: &[TokenOwner], pool: &PoolInfo) -> PoolCard {
    let (state, mark) = pool_state(pool, &context.input.words);
    let diagnostics = section(pool, &context.input.words);
    let count = format!("{} of {} up", pool.runners_up, pool.slots);
    let mut tags = Vec::new();
    if diagnostics.as_ref().is_some_and(|section| section.on) {
        tags.push("diagnostics on".to_string());
    }
    let from = match context.resident {
        Resident::LostContact { last_heard_ms, .. } => {
            Some(format!("from {}", context.input.clock.when(last_heard_ms)))
        }
        _ => None,
    };
    let mut line = vec![state.clone(), count.clone()];
    line.extend(tags.iter().cloned());
    line.extend(from.iter().cloned());
    let (note, pill) = match pool_note(context, repositories, pool) {
        Some((text, pill)) => (Some(text), Some(pill)),
        None => (pool.reason.as_deref().map(plain), None),
    };
    let github_notes = github::notes(context, pool, pill.is_some());
    let every_runner_stopped = pool
        .runners
        .iter()
        .all(|runner| runner.kind() == RunnerState::Stopped);
    PoolCard {
        name: plain(&pool.name),
        repository: plain(&pool.repository),
        organization: pool.organization.as_deref().map(plain),
        runner_group: pool.runner_group.as_deref().map(plain),
        state,
        mark: (!context.is_stale()).then_some(mark).flatten(),
        count,
        tags,
        from,
        line: line.join(" · "),
        on_demand: on_demand(context, pool),
        labels: labels(pool),
        note,
        pill,
        github_notes,
        runners: if every_runner_stopped {
            Vec::new()
        } else {
            pool.runners
                .iter()
                .map(|runner| runner_row(context, pool, runner))
                .collect()
        },
        diagnostics,
    }
}

/// every pool of the snapshot, in the agent's order.
pub fn cards(context: &Context<'_>) -> Vec<PoolCard> {
    let repositories = token_owners(context);
    context
        .pools
        .iter()
        .map(|pool| card(context, &repositories, pool))
        .collect()
}
