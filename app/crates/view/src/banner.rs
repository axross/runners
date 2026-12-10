//! the banner that leads the list: what the agent is doing or why it is stopped, in
//! the words of the boards, with the one action that resolves it.

use marshal_cli::agent::machine::{NOT_STARTED_AT_LAUNCH, RESUME_NO_GATEWAY, RESUME_WAITING};
use marshal_cli::agent::snapshot::WarningKind;
use serde::Serialize;

use crate::clock::elapsed;
use crate::confirm::confirmation;
use crate::control::{Action, Control, Look, control};
use crate::host::HostWords;
use crate::input::Cause;
use crate::next_step::{NextStep, json_refused};
use crate::state::{Context, ImageStatus, Resident, Stop};
use crate::text::{counted, plain};
use crate::tokens;
use crate::view::MessageLink;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BannerKind {
    StoppedByYou,
    Stopping,
    Starting,
    Building,
    StoppingBuild,
    NoConfiguration,
    InvalidConfiguration,
    ImageCannotRunJobs,
    BuildFailed,
    NoPoolStarted,
    RestartLimit,
    StoppedForAnotherReason,
    Restarting,
    WaitingForDocker,
    LostContact,
    ImageOutOfDate,
    EveryRunnerBacksOff,
    ContainerLeft,
    NoTokens,
    Truncated,
    Quitting,
    UnknownState,
    GithubPaused,
    AfterMoved,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Tone {
    Neutral,
    Warning,
    Error,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Banner {
    pub kind: BannerKind,
    pub tone: Tone,
    pub heading: String,
    /// the lines under the heading, each on its own.
    pub lines: Vec<String>,
    /// the one action that resolves it, solid.
    pub action: Option<Control>,
    pub link: Option<MessageLink>,
    /// what the window's live region says when the banner appears.
    pub announcement: String,
}

/// how long before the stop a build may have ended for the stop to be that build's.
const BUILD_STOP_SLACK_MS: u64 = 10_000;

fn banner(
    kind: BannerKind,
    tone: Tone,
    heading: &str,
    lines: Vec<String>,
    announcement: String,
) -> Banner {
    Banner {
        kind,
        tone,
        heading: heading.to_string(),
        lines,
        action: None,
        link: None,
        announcement,
    }
}

/// the heading and the sentence that leads the body, as the live region reads them.
fn spoken(heading: &str, lead: &str) -> String {
    format!("{heading}. {lead}")
}

fn with_action(mut banner: Banner, action: Option<Control>) -> Banner {
    banner.action = action;
    banner
}

fn log_says_why(words: &HostWords) -> String {
    format!("the log in {} says why", words.log_folder)
}

/// the agent's words for a refusal, with "this CLI" in the words Marshal uses and a
/// capital where they start a line.
fn agent_words(message: &str) -> String {
    crate::text::capitalised(&plain(message).replace("this CLI needs", "Marshal needs"))
}

fn build_control(context: &Context<'_>, label: &str) -> Control {
    control(context, Action::BuildImage, label, Look::Solid, None)
}

fn stop_build_control(context: &Context<'_>) -> Control {
    let confirmation = confirmation(context, &Action::StopBuild);
    control(
        context,
        Action::StopBuild,
        "Stop the Build",
        Look::Destructive,
        confirmation,
    )
}

/// when the running build began.
fn build_started(context: &Context<'_>) -> u64 {
    context
        .snapshot
        .and_then(|snapshot| snapshot.agent.build.as_ref())
        .filter(|build| build.outcome == "building")
        .map_or(context.since_ms, |build| build.started)
}

fn stopped_by_you(context: &Context<'_>) -> Banner {
    let mut lines = Vec::new();
    if built_just_before_the_stop(context, "ready") {
        lines.push(format!("The {} is ready.", context.input.words.image));
    }
    let not_started_at_launch = context
        .snapshot
        .and_then(|snapshot| snapshot.agent.reason.as_ref())
        .is_some_and(|reason| reason.message == NOT_STARTED_AT_LAUNCH);
    if not_started_at_launch {
        lines.push(
            "They were not started at launch, because start_runners_on_launch is off in config.toml."
                .to_string(),
        );
    }
    lines.push("They stay stopped until you choose Start All.".to_string());
    let mut heading = "Runners stopped by you".to_string();
    if let Some((headline, left)) = leftovers(context) {
        heading.push_str("; ");
        heading.push_str(&headline);
        lines.splice(0..0, left);
    }
    banner(
        BannerKind::StoppedByYou,
        Tone::Neutral,
        &heading,
        lines,
        heading.clone(),
    )
}

/// whether the latest build ended with `outcome` just before the agent stopped.
pub fn built_just_before_the_stop(context: &Context<'_>, outcome: &str) -> bool {
    context
        .snapshot
        .and_then(|snapshot| {
            let build = snapshot.agent.build.as_ref()?;
            let finished = build.finished?;
            (build.outcome == outcome
                && snapshot.agent.since.abs_diff(finished) <= BUILD_STOP_SLACK_MS)
                .then_some(())
        })
        .is_some()
        && matches!(context.resident, Resident::Stopped(Stop::ByYou))
}

fn left_headline(count: usize, words: &HostWords) -> String {
    if count == 1 {
        format!("a {} could not be removed", words.workload)
    } else {
        format!("some {} could not be removed", words.workloads)
    }
}

fn left_line(names: &[&str], words: &HostWords) -> String {
    let verb = if names.len() == 1 {
        "remains"
    } else {
        "remain"
    };
    format!(
        "{} {verb}; the next start removes {}. {}.",
        crate::text::list_of(&names.iter().map(|name| plain(name)).collect::<Vec<_>>()),
        if names.len() == 1 { "it" } else { "them" },
        crate::text::capitalised(&log_says_why(words)),
    )
}

/// the leftovers' headline and lines: what the next start removes, then M3's VMs of
/// pools no longer configured, which Marshal never deletes.
fn leftovers(context: &Context<'_>) -> Option<(String, Vec<String>)> {
    let snapshot = context.snapshot?;
    let words = &context.input.words;
    let names = |unconfigured: bool| -> Vec<&str> {
        snapshot
            .leftovers
            .iter()
            .filter(|left| (left.kind == "vm_unconfigured_pool") == unconfigured)
            .map(|left| left.name.as_str())
            .collect()
    };
    let (unconfigured, removable) = (names(true), names(false));
    let mut lines = Vec::new();
    if !removable.is_empty() {
        lines.push(left_line(&removable, words));
    }
    if !unconfigured.is_empty() {
        lines.push(unconfigured_line(&unconfigured, words));
    }
    let headline = if removable.is_empty() {
        unconfigured_headline(unconfigured.len())
    } else {
        left_headline(removable.len(), words)
    };
    (!lines.is_empty()).then_some((headline, lines))
}

fn unconfigured_headline(count: usize) -> String {
    if count == 1 {
        "a VM of a pool no longer configured remains".to_string()
    } else {
        "some VMs of pools no longer configured remain".to_string()
    }
}

fn unconfigured_line(names: &[&str], words: &HostWords) -> String {
    let (verb, it) = if names.len() == 1 {
        ("is", "it")
    } else {
        ("are", "them")
    };
    format!(
        "{} {verb} from a pool no longer configured, so Marshal does not delete {it}; {} says how to delete {it}.",
        crate::text::list_of(&names.iter().map(|name| plain(name)).collect::<Vec<_>>()),
        words.host_document,
    )
}

/// why the agent before this launch ended, when Marshal was moved, renamed or replaced
/// while it ran; shown for this launch, while Marshal is in control.
fn after_moved(context: &Context<'_>) -> Option<Banner> {
    let in_control = !matches!(
        context.resident,
        Resident::StartingMarshal
            | Resident::NoAgent
            | Resident::NotAnswering
            | Resident::LockHeld
            | Resident::OutsideApplications
    );
    (context.input.after_moved && in_control).then(|| {
        let heading = "The last agent ended because Marshal was moved";
        banner(
            BannerKind::AfterMoved,
            Tone::Neutral,
            heading,
            vec![
                "Marshal was moved, renamed or replaced while it ran, so its agent stopped every runner and ended. This copy started a new agent.".to_string(),
            ],
            heading.to_string(),
        )
    })
}

fn leftover_banner(context: &Context<'_>) -> Option<Banner> {
    if matches!(context.resident, Resident::Stopped(Stop::ByYou)) {
        return None;
    }
    let (headline, lines) = leftovers(context)?;
    let heading = crate::text::capitalised(&headline);
    Some(banner(
        BannerKind::ContainerLeft,
        Tone::Warning,
        &heading,
        lines,
        heading.clone(),
    ))
}

fn stopped(context: &Context<'_>, stop: &Stop) -> Banner {
    let path = &context.configuration_path;
    let message = context
        .snapshot
        .and_then(|snapshot| snapshot.agent.reason.as_ref())
        .map(|reason| reason.message.as_str())
        .unwrap_or_default();
    match stop {
        Stop::ByYou => stopped_by_you(context),
        Stop::NoConfiguration => {
            let heading = "Stopped: there is no configuration";
            let lead = format!("{path} does not exist");
            let next = match NextStep::of(context) {
                NextStep::QuitAndLaunch => crate::text::MIGRATE_ON_NEXT_START.to_string(),
                step => format!(
                    "Create it as Marshal's operations document describes, then {}.",
                    step.choose()
                ),
            };
            banner(
                BannerKind::NoConfiguration,
                Tone::Error,
                heading,
                vec![lead.clone(), next],
                spoken(heading, &lead),
            )
        }
        Stop::InvalidConfiguration => {
            // config.json was refused at its migration, so no config.toml was written
            let json = json_refused(context);
            let heading = if json {
                "Stopped: config.json is not valid, so it was not migrated"
            } else {
                "Stopped: the configuration is not valid"
            };
            let problems = context
                .snapshot
                .map(|snapshot| snapshot.configuration.problems.as_slice())
                .unwrap_or_default();
            let mut lines: Vec<String> = problems.iter().map(|problem| plain(problem)).collect();
            if lines.is_empty() {
                lines.push(plain(message));
            }
            let lead = lines.first().cloned().unwrap_or_default();
            let file = if json {
                path.strip_suffix("config.toml").map_or_else(
                    || "config.json".to_string(),
                    |folder| format!("{folder}config.json"),
                )
            } else {
                path.clone()
            };
            lines.push(format!(
                "Fix {file}, then {}.",
                NextStep::of(context).choose()
            ));
            banner(
                BannerKind::InvalidConfiguration,
                Tone::Error,
                heading,
                lines,
                spoken(heading, &lead),
            )
        }
        Stop::ImageUnusable => {
            let image = context.input.words.image;
            let heading = &format!("Stopped: the {image} cannot run jobs");
            let lead = agent_words(message);
            let lines = vec![
                lead.clone(),
                format!("Build the {image}, then choose Start All."),
            ];
            with_action(
                banner(
                    BannerKind::ImageCannotRunJobs,
                    Tone::Error,
                    heading,
                    lines,
                    spoken(heading, &lead),
                ),
                Some(build_control(context, "Build Image")),
            )
        }
        Stop::ImageBuildFailed => build_failed(context),
        Stop::NoPoolStarted => {
            let heading = "Stopped: no pool could start";
            let (lead, lines) = if context.every_pool_lacks_a_token() {
                let (lead, next) = if context.pools.iter().any(|pool| pool.organization.is_some()) {
                    (
                        "Every pool was skipped because it has no token.",
                        "Set the tokens in the Tokens tab, then choose Start All.",
                    )
                } else {
                    (
                        "Every pool was skipped because its repository has no token.",
                        "Set a token for each repository, then choose Start All.",
                    )
                };
                (lead, vec![format!("{lead} {next}")])
            } else {
                let lead = "Each pool below says why.";
                (
                    lead,
                    vec![format!("{lead} Fix them, then choose Start All.")],
                )
            };
            banner(
                BannerKind::NoPoolStarted,
                Tone::Error,
                heading,
                lines,
                spoken(heading, lead),
            )
        }
        Stop::RestartLimit => {
            let heading = format!(
                "Stopped: the runtime core failed {} times within {} minutes",
                crate::text::RESTART_FAILURES,
                crate::text::restart_window_minutes()
            );
            let lead = format!(
                "{}.",
                crate::text::capitalised(&log_says_why(&context.input.words))
            );
            banner(
                BannerKind::RestartLimit,
                Tone::Error,
                &heading,
                vec![format!("{lead} Start All tries again.")],
                spoken(&heading, &lead),
            )
        }
        Stop::Signal(_) | Stop::Other(_) => {
            let heading = "Runners stopped";
            let lead = if message.is_empty() {
                "The agent gave no reason.".to_string()
            } else {
                crate::text::capitalised(&plain(message))
            };
            let too_often = stop.resumed_too_often();
            // only a sleep or a network change arms a resume, so an unknown stop offers Start All
            let resume = context
                .resume()
                .filter(|_| matches!(stop, Stop::Signal(_)) && !too_often);
            let (next, said) = match resume {
                Some(RESUME_WAITING) => (
                    "They start again on their own once the network they stopped on has \
                     settled; on another network they stay stopped until you choose Start All, \
                     which also starts them now.",
                    "They start again on their own once the network they stopped on has settled.",
                ),
                Some(RESUME_NO_GATEWAY) => (
                    "They will not start again on their own on this network. Choose Start All \
                     to run them again.",
                    "They will not start again on their own on this network.",
                ),
                _ => (
                    "Choose Start All to run them again.",
                    "Choose Start All to run them again.",
                ),
            };
            // an unknown stop cannot say what the runners will do, so it is said as its
            // reason alone
            let announcement = if matches!(stop, Stop::Other(_)) {
                spoken(heading, &lead)
            } else {
                let reason = format!("{}.", lead.trim_end_matches('.'));
                // the agent's reason for resuming too often already says they stay stopped
                if too_often {
                    spoken(heading, &reason)
                } else {
                    spoken(heading, &format!("{reason} {said}"))
                }
            };
            banner(
                BannerKind::StoppedForAnotherReason,
                // a sleep or network stop is W1's stop by an error unless a resume is armed
                if stop.is_error(context.resume_armed()) {
                    Tone::Error
                } else {
                    Tone::Neutral
                },
                heading,
                vec![lead, next.to_string()],
                announcement,
            )
        }
    }
}

fn build_failed(context: &Context<'_>) -> Banner {
    let heading = &format!("The {} build failed", context.input.words.image_short);
    let build = context
        .snapshot
        .and_then(|snapshot| snapshot.agent.build.as_ref());
    let mut lines = Vec::new();
    if let Some(finished) = build.and_then(|build| build.finished.map(|end| (build.started, end))) {
        lines.push(format!(
            "The build failed after {}.",
            elapsed(finished.1.saturating_sub(finished.0))
        ));
    }
    if let Some(message) = build.and_then(|build| build.message.as_deref()) {
        lines.push(crate::text::capitalised(&plain(message)));
    }
    lines.push(format!(
        "{}'s output is in the log in {}.",
        context.input.words.engine, context.input.words.log_folder
    ));
    let lead = lines.first().cloned().unwrap_or_default();
    with_action(
        banner(
            BannerKind::BuildFailed,
            Tone::Error,
            heading,
            lines,
            spoken(heading, &lead),
        ),
        Some(build_control(context, "Build Again")),
    )
}

fn building(context: &Context<'_>, stopping: bool) -> Banner {
    if stopping {
        let heading = "Stopping the build";
        return with_action(
            banner(
                BannerKind::StoppingBuild,
                Tone::Neutral,
                heading,
                vec!["Up to 30 s.".to_string()],
                heading.to_string(),
            ),
            Some(stop_build_control(context)),
        );
    }
    let heading = &format!("Building the {}", context.input.words.image);
    let so_far = format!(
        "{} so far. {}'s output goes to the log in {}.",
        elapsed(
            context
                .input
                .clock
                .now_ms
                .saturating_sub(build_started(context))
        ),
        context.input.words.engine,
        context.input.words.log_folder
    );
    let line = match &context.image_name {
        Some(name) => format!("{name} · {so_far}"),
        None => so_far,
    };
    with_action(
        banner(
            BannerKind::Building,
            Tone::Neutral,
            heading,
            vec![line],
            heading.to_string(),
        ),
        Some(stop_build_control(context)),
    )
}

fn stopping(context: &Context<'_>) -> Banner {
    let heading = "Stopping all runners";
    let line = if context.up_in_all_pools > 0 {
        "Up to 30 s. Any job running on them fails."
    } else {
        "Up to 30 s."
    };
    banner(
        BannerKind::Stopping,
        Tone::Neutral,
        heading,
        vec![line.to_string()],
        heading.to_string(),
    )
}

fn quitting(context: &Context<'_>) -> Banner {
    let heading = "Quitting Marshal";
    let mut lines = Vec::new();
    if context.up_in_all_pools > 0 {
        lines.push(
            "Stopping all runners first: up to 30 s. Any job running on them fails.".to_string(),
        );
    }
    lines.push("The window closes with the app.".to_string());
    banner(
        BannerKind::Quitting,
        Tone::Neutral,
        heading,
        lines,
        heading.to_string(),
    )
}

fn lost_contact(context: &Context<'_>, last_heard_ms: u64, cause: Cause) -> Banner {
    let heading = "Lost contact with the agent";
    let from = format!(
        "The list below is from {} and may be out of date.",
        context.input.clock.when(last_heard_ms)
    );
    let (why, action) = match cause {
        Cause::Dropped => (
            "Reconnecting; Marshal starts the agent once.".to_string(),
            None,
        ),
        Cause::RestartFailed => (
            format!(
                "Marshal started the agent again and it did not answer; {}.",
                log_says_why(&context.input.words)
            ),
            Some(control(
                context,
                Action::TryAgain,
                "Try Again",
                Look::Solid,
                None,
            )),
        ),
        Cause::Busy => (
            "The agent is busy; Marshal tries again every 5 s.".to_string(),
            Some(control(
                context,
                Action::TryAgain,
                "Try Again",
                Look::Solid,
                None,
            )),
        ),
    };
    with_action(
        banner(
            BannerKind::LostContact,
            Tone::Warning,
            heading,
            vec![format!("{from} {why}")],
            spoken(heading, &why),
        ),
        action,
    )
}

fn running(context: &Context<'_>) -> Option<Banner> {
    if let Some(due) = context.restart_due {
        let heading = format!("Restarting at {}", context.input.clock.when(due));
        let lead = format!(
            "The runtime core failed; it restarts after {}.",
            crate::text::restart_waits()
        );
        return Some(banner(
            BannerKind::Restarting,
            Tone::Warning,
            &heading,
            vec![
                format!(
                    "{lead} {}.",
                    crate::text::capitalised(&log_says_why(&context.input.words))
                ),
                "No pools are listed until it restarts.".to_string(),
            ],
            spoken(&heading, &lead),
        ));
    }
    if context.waiting_for_docker() {
        let heading = context.input.words.waiting;
        let line = context.input.words.start_engine;
        return Some(banner(
            BannerKind::WaitingForDocker,
            Tone::Warning,
            heading,
            vec![line.to_string()],
            spoken(heading, line),
        ));
    }
    if context.every_runner_backs_off() {
        let heading = "Every runner is backing off";
        let lines = if context.image.is_unusable() {
            let contract = crate::footer::contract(context).unwrap_or_default();
            vec![
                format!(
                    "{}: {contract}.",
                    crate::text::capitalised(context.input.words.image)
                ),
                format!(
                    "The {} was replaced outside Marshal. Stop the runners, then choose Build Image.",
                    context.input.words.image_short
                ),
            ]
        } else {
            vec!["Each runner's reason is on its row below.".to_string()]
        };
        let lead = lines.first().cloned().unwrap_or_default();
        return Some(banner(
            BannerKind::EveryRunnerBacksOff,
            Tone::Error,
            heading,
            lines,
            spoken(heading, &lead),
        ));
    }
    out_of_date(context)
}

/// the banner for an image that runs jobs but should be built again.
fn out_of_date(context: &Context<'_>) -> Option<Banner> {
    if context.image != ImageStatus::OutOfDate {
        return None;
    }
    let image = context.snapshot?.images.first()?;
    let (kind, days) = image.known_warnings().find_map(|(kind, warning)| {
        matches!(kind, WarningKind::ImageOld | WarningKind::PackagesOld)
            .then_some((kind, warning.days))
    })?;
    let age = days.map_or_else(String::new, |days| {
        if kind == WarningKind::PackagesOld {
            format!(
                "the {}'s operating-system packages are {} old and it should be rebuilt",
                context.input.words.image_short,
                counted(u32::try_from(days).unwrap_or(u32::MAX), "day", "days")
            )
        } else {
            format!(
                "the {} is {} old and should be rebuilt",
                context.input.words.image_short,
                counted(u32::try_from(days).unwrap_or(u32::MAX), "day", "days")
            )
        }
    });
    let heading = &format!("The {} is out of date", context.input.words.image);
    let mut lines = Vec::new();
    if !age.is_empty() {
        lines.push(age);
    }
    lines.push(
        "It still runs jobs. To build it again, stop the runners, then choose Build Image."
            .to_string(),
    );
    let lead = lines.first().cloned().unwrap_or_default();
    Some(banner(
        BannerKind::ImageOutOfDate,
        Tone::Warning,
        heading,
        lines,
        spoken(heading, &lead),
    ))
}

fn unknown_state(state: &str) -> Banner {
    let heading = "Marshal does not know what the agent is doing";
    let line = format!(
        "The agent reports the state \u{201c}{state}\u{201d}, which this version of Marshal does not know."
    );
    banner(
        BannerKind::UnknownState,
        Tone::Warning,
        heading,
        vec![line.clone()],
        spoken(heading, &line),
    )
}

fn no_tokens(context: &Context<'_>) -> Option<Banner> {
    let repositories = tokens::token_owners(context);
    if repositories.is_empty() || repositories.iter().any(|repository| repository.has_token) {
        return None;
    }
    // a store that failed to answer does not show that no token is stored
    if repositories
        .iter()
        .any(|repository| tokens::store_problem(context, &repository.key).is_some())
    {
        return None;
    }
    if matches!(context.resident, Resident::Stopped(Stop::NoPoolStarted))
        && context.every_pool_lacks_a_token()
    {
        return None;
    }
    let (heading, line) = if repositories.iter().any(|owner| owner.organization) {
        (
            "No token is set yet",
            "Set the tokens in the Tokens tab, then choose Start All.",
        )
    } else {
        (
            "No repository has a token yet",
            "Set a token for each repository, then choose Start All.",
        )
    };
    Some(banner(
        BannerKind::NoTokens,
        Tone::Warning,
        heading,
        vec![line.to_string()],
        spoken(heading, line),
    ))
}

fn truncated(context: &Context<'_>) -> Option<Banner> {
    let omitted = &context.snapshot?.omitted;
    let words = &context.input.words;
    let leftover = format!("leftover {}", words.workload);
    let leftovers = format!("leftover {}", words.workloads);
    let images = format!("{}s", words.image_short);
    let parts: Vec<String> = [
        (omitted.runners, "runner", "runners"),
        (omitted.pools, "pool", "pools"),
        (
            omitted.problems,
            "configuration problem",
            "configuration problems",
        ),
        (omitted.repositories, "repository", "repositories"),
        (omitted.organizations, "organisation", "organisations"),
        (omitted.leftovers, leftover.as_str(), leftovers.as_str()),
        (omitted.images, words.image_short, images.as_str()),
    ]
    .into_iter()
    .filter(|(count, _, _)| *count > 0)
    .map(|(count, one, many)| counted(count, one, many))
    .collect();
    if parts.is_empty() {
        return None;
    }
    let heading = "Part of the list is left out";
    let line = format!(
        "The agent's list was too large to send whole. Not shown: {}.",
        crate::text::list_of(&parts)
    );
    Some(banner(
        BannerKind::Truncated,
        Tone::Warning,
        heading,
        vec![line.clone()],
        spoken(heading, &line),
    ))
}

/// the banners of the list, first the one that says what the agent is doing.
pub fn banners(context: &Context<'_>) -> Vec<Banner> {
    let state = match &context.resident {
        Resident::Running => running(context),
        Resident::Resuming => Some(banner(
            BannerKind::Starting,
            Tone::Neutral,
            "Starting all runners",
            vec!["Reading the configuration and checking the image.".to_string()],
            "Starting all runners".to_string(),
        )),
        Resident::Stopping => Some(stopping(context)),
        Resident::Building { stopping } => Some(building(context, *stopping)),
        Resident::Stopped(stop) => Some(stopped(context, stop)),
        Resident::Quitting => Some(quitting(context)),
        Resident::LostContact {
            last_heard_ms,
            cause,
        } => Some(lost_contact(context, *last_heard_ms, *cause)),
        Resident::Unknown(state) => Some(unknown_state(state)),
        Resident::StartingMarshal
        | Resident::NoAgent
        | Resident::NotAnswering
        | Resident::LockHeld
        | Resident::OutsideApplications => None,
    };
    state
        .into_iter()
        .chain(after_moved(context))
        .chain(leftover_banner(context))
        .chain(no_tokens(context))
        .chain(truncated(context))
        .chain(crate::github::paused_banner(context))
        .map(|mut banner| {
            banner.link = MessageLink::for_lines(&banner.lines, &context.input.words);
            banner
        })
        .collect()
}
