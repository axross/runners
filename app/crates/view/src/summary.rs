//! the summary: the heading and the line under it, the menu's first line and the icon's
//! tooltip, which say what the runners are doing in the same words.

use marshal_cli::agent::StopReason;
use serde::Serialize;

use crate::github;
use crate::state::{Context, Resident, Stop};
use crate::text::{Gap, capitalised, counted_with, list_of, plain};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Summary {
    /// "3 of 6 runners up", the count as it is now.
    pub heading: String,
    /// since when and why: "Running since today 03:15 · 3 pools, 1 skipped".
    pub line: String,
    /// the menu's first line: the settled count and listeners, with the state's word in
    /// front of it while it changes.
    pub menu_line: String,
    /// what the live region says of the summary: the menu's line, with the runners
    /// GitHub reports running jobs.
    pub spoken: String,
    /// the icon's tooltip, which is also its accessible name.
    pub tooltip: String,
}

/// what the tooltip says before the phrase.
const TOOLTIP_PREFIX: &str = "Marshal: ";

/// the UTF-16 units of the Windows tooltip's text: it holds 128, the terminating NUL
/// included, and cuts a longer one.
const TOOLTIP_UNITS: usize = 127;

/// the most pools a phrase names; more are counted.
const NAMED_AT_MOST: usize = 2;

fn count_phrase(up: u32, wanted: u32) -> String {
    if wanted == 0 {
        "no runners up".to_string()
    } else if up == wanted && wanted >= 2 {
        format!("all {wanted} runners up")
    } else {
        format!("{up} of {wanted} runners up")
    }
}

/// "ci-large not listening", or "2 on-demand pools not listening" when there are more
/// than two or the tooltip would be cut: the pools are named only while
/// [`TOOLTIP_PREFIX`], `count` (the count phrase they follow) and the clause fit in
/// [`TOOLTIP_UNITS`]. `gap` joins the count to its word. `None` while every listener
/// listens.
fn listener_clause(count: &str, not_listening: &[String], gap: Gap) -> Option<String> {
    if not_listening.is_empty() {
        return None;
    }
    let named = format!("{} not listening", list_of(not_listening));
    let units = format!("{TOOLTIP_PREFIX}{count}, {named}")
        .encode_utf16()
        .count();
    if not_listening.len() <= NAMED_AT_MOST && units <= TOOLTIP_UNITS {
        return Some(named);
    }
    let pools = u32::try_from(not_listening.len()).unwrap_or(u32::MAX);
    Some(format!(
        "{} not listening",
        counted_with(pools, "on-demand pool", "on-demand pools", gap)
    ))
}

/// whether the state is the running one that nothing else qualifies (no drain, no
/// restart due, not waiting for the engine), the only state whose phrase and line say
/// which listeners do not listen. A host with only on-demand pools has no count for the
/// clause to follow.
fn plain_running(context: &Context<'_>) -> bool {
    matches!(context.resident, Resident::Running)
        && updating(context, Gap::Plain).is_none()
        && context.restart_due.is_none()
        && !context.waiting_for_docker()
        && context.always_on_wanted > 0
}

/// the running state's phrase: the count, then the pools that do not listen.
fn running_phrase(context: &Context<'_>) -> String {
    let count = count_phrase(context.always_on_up_settled, context.always_on_wanted);
    if !plain_running(context) {
        return count;
    }
    match listener_clause(&count, &context.not_listening_settled, Gap::Plain) {
        Some(clause) => format!("{count}, {clause}"),
        None => count,
    }
}

/// " · ci-large not listening", for the context line of the running state: it names or
/// counts the pools as the phrase does, from the count and the listeners as they are
/// now, so once they settle the two agree.
fn listeners_not_listening(context: &Context<'_>) -> String {
    if !plain_running(context) {
        return String::new();
    }
    let count = count_phrase(context.always_on_up, context.always_on_wanted);
    listener_clause(&count, &context.not_listening, Gap::NoBreak)
        .map_or_else(String::new, |clause| format!(" · {clause}"))
}

/// `word` ahead of the count, or alone while there is no target to count against.
fn with_count(word: &str, up: u32, wanted: u32) -> String {
    if wanted == 0 {
        word.to_string()
    } else {
        format!("{word}, {}", count_phrase(up, wanted))
    }
}

/// what a stop says of itself: the state's words and, where it has one, the clause that
/// says why or what follows. the phrase reads "stopped, <clause>" and the context line
/// "Stopped since <time> · <clause>"; a sleep or a network change names itself in the
/// state's words, as "stopped after a sleep". `gap` joins the clause's count to its word.
fn stop_words(stop: &Stop, context: &Context<'_>, gap: Gap) -> (String, Option<String>) {
    let words = &context.input.words;
    let (state, clause) = match stop {
        Stop::ByYou => return ("stopped by you".into(), None),
        Stop::Other(_) => return ("stopped".into(), None),
        Stop::NoConfiguration => ("stopped", "there is no configuration".to_string()),
        Stop::InvalidConfiguration => ("stopped", "the configuration is not valid".to_string()),
        Stop::ImageUnusable => ("stopped", format!("the {} cannot run jobs", words.image)),
        Stop::NoPoolStarted => ("stopped", "no pool could start".to_string()),
        Stop::RestartLimit => (
            "stopped",
            format!(
                "the runtime core failed {}{}times",
                crate::text::RESTART_FAILURES,
                gap.as_str()
            ),
        ),
        Stop::ImageBuildFailed => ("stopped", format!("the {} build failed", words.image_short)),
        Stop::Signal(_) if stop.resumed_too_often() => {
            ("stopped", "the runners resumed too often".to_string())
        }
        Stop::Signal(code) => {
            // a signal code this version lacks says only "stopped", not "after a sleep"
            let cause = if code == StopReason::NETWORK_CHANGED {
                "a network change"
            } else if code == StopReason::SLEPT {
                "a sleep"
            } else {
                return ("stopped".into(), None);
            };
            let state = format!("stopped after {cause}");
            return (
                state,
                context
                    .resume_armed()
                    .then(|| "the runners start again on the network they stopped on".to_string()),
            );
        }
    };
    (state.to_string(), Some(clause))
}

fn stop_phrase(stop: &Stop, context: &Context<'_>) -> String {
    // "stopped" alone would not say what stopped, so an unknown stop's phrase names the
    // runners; its line's "Stopped since …" names the same state
    if matches!(stop, Stop::Other(_)) {
        return "runners stopped".into();
    }
    match stop_words(stop, context, Gap::Plain) {
        (state, Some(clause)) => format!("{state}, {clause}"),
        (state, None) => state,
    }
}

/// while the agent drains for an update, what it is waiting for: "updating to 1.4.0:
/// waiting for 2 runners to finish", or "updating to 1.4.0" once it waits for none. The
/// agent's state stays running meanwhile, so a pending stop or quit is shown instead.
/// `gap` joins the count of runners to its word.
pub(crate) fn updating(context: &Context<'_>, gap: Gap) -> Option<String> {
    if !matches!(context.resident, Resident::Running) {
        return None;
    }
    let update = context.snapshot?.agent.update.as_ref()?;
    let version = plain(&update.version);
    Some(match update.waiting {
        0 => format!("updating to {version}"),
        waiting => format!(
            "updating to {version}: waiting for {} to finish",
            counted_with(waiting, "runner", "runners", gap)
        ),
    })
}

/// what the tooltip says after "Marshal: ".
fn phrase(context: &Context<'_>) -> String {
    let (up, settled, wanted) = (
        context.always_on_up,
        context.always_on_up_settled,
        context.always_on_wanted,
    );
    if let Some(updating) = updating(context, Gap::Plain) {
        return updating;
    }
    match &context.resident {
        Resident::Running if context.restart_due.is_some() => {
            "restarting after a failure".to_string()
        }
        Resident::Running if context.waiting_for_docker() => {
            format!("waiting for {}", context.input.words.engine)
        }
        Resident::Running => running_phrase(context),
        Resident::Resuming => with_count("starting", settled, wanted),
        Resident::Stopping => with_count("stopping", up, wanted),
        Resident::Quitting => with_count("quitting", up, wanted),
        Resident::Building { stopping: false } => {
            format!("building the {}", context.input.words.image)
        }
        Resident::Building { stopping: true } => "stopping the build".to_string(),
        Resident::Stopped(stop) => stop_phrase(stop, context),
        Resident::StartingMarshal => "starting".to_string(),
        Resident::NoAgent => "agent not reachable".to_string(),
        Resident::NotAnswering => "the agent is not answering".to_string(),
        Resident::LockHeld => "another Marshal is running".to_string(),
        Resident::OutsideApplications => "not in Applications".to_string(),
        Resident::LostContact { .. } => "lost contact with the agent".to_string(),
        Resident::Unknown(_) => "the agent is in a state this version does not know".to_string(),
    }
}

/// " · 2 on-demand runners running", or nothing while none runs. It leaves the zero out,
/// so a host without an on-demand pool reads as before.
fn on_demand_running(context: &Context<'_>) -> String {
    match context.on_demand_up {
        0 => String::new(),
        count => format!(
            " · {}",
            counted_with(
                count,
                "on-demand runner running",
                "on-demand runners running",
                Gap::NoBreak
            )
        ),
    }
}

/// the state the phrase names, with its time where it has one, then the line's other
/// facts after " · ": "Running since today 03:15 · 3 pools, 1 skipped · ci-large not
/// listening · 2 on-demand runners running", "Stopped since today 03:41 · the runtime
/// core failed 4 times".
/// while the agent drains for an update, what it waits for instead. A count never
/// breaks from the word after it, so each is joined to it by a no-break space.
fn since_line(context: &Context<'_>) -> String {
    if let Some(updating) = updating(context, Gap::NoBreak) {
        return format!(
            "{}{}",
            capitalised(&updating),
            github::running_jobs_phrase(context, Gap::NoBreak)
        );
    }
    let clock = &context.input.clock;
    let since = |word: &str| format!("{word} since {}", clock.when_with_day(context.since_ms));
    let pools = || {
        if context.pools.is_empty() {
            return String::new();
        }
        let total = u32::try_from(context.pools.len()).unwrap_or(u32::MAX);
        let skipped = context
            .pools
            .iter()
            .filter(|pool| pool.state == "skipped")
            .count();
        let skipped = u32::try_from(skipped).unwrap_or(u32::MAX);
        let mut text = format!(" · {}", counted_with(total, "pool", "pools", Gap::NoBreak));
        if skipped > 0 {
            text.push_str(&format!(", {skipped}{}skipped", Gap::NoBreak.as_str()));
        }
        text
    };
    match &context.resident {
        Resident::Running | Resident::Resuming => {
            let resuming = matches!(context.resident, Resident::Resuming);
            let state = if resuming {
                since("Starting")
            } else if let Some(due) = context.restart_due {
                format!(
                    "Restarting after a failure at {} · running since {}",
                    clock.when(due),
                    clock.when_with_day(context.since_ms)
                )
            } else if context.waiting_for_docker() {
                format!(
                    "{} · running since {}",
                    context.input.words.waiting,
                    clock.when_with_day(context.since_ms)
                )
            } else {
                since("Running")
            };
            format!(
                "{state}{}{}{}{}",
                pools(),
                listeners_not_listening(context),
                on_demand_running(context),
                github::running_jobs_phrase(context, Gap::NoBreak)
            )
        }
        Resident::Stopping => since("Stopping"),
        Resident::Quitting => since("Quitting"),
        Resident::Building { stopping: false } => {
            since(&format!("Building the {}", context.input.words.image))
        }
        Resident::Building { stopping: true } => since("Stopping the build"),
        Resident::Stopped(stop) => match stop_words(stop, context, Gap::NoBreak) {
            (state, Some(clause)) => format!("{} · {clause}", since(&capitalised(&state))),
            (state, None) => since(&capitalised(&state)),
        },
        Resident::LostContact { last_heard_ms, .. } => {
            format!(
                "Last heard from the agent at {}",
                clock.when(*last_heard_ms)
            )
        }
        Resident::Unknown(_) => "The agent's state is not known to this version".to_string(),
        Resident::StartingMarshal
        | Resident::NoAgent
        | Resident::NotAnswering
        | Resident::LockHeld
        | Resident::OutsideApplications => String::new(),
    }
}

pub fn summary(context: &Context<'_>) -> Summary {
    let phrase = phrase(context);
    let no_target = context.always_on_wanted == 0
        && matches!(&context.resident, Resident::Stopped(stop) if stop.lacks_configuration());
    let menu_line = if no_target {
        "No runners up".to_string()
    } else {
        capitalised(&phrase)
    };
    let spoken = if context.agent_runs() {
        format!(
            "{menu_line}{}",
            github::running_jobs_phrase(context, Gap::Plain)
        )
    } else {
        menu_line.clone()
    };
    Summary {
        heading: capitalised(&count_phrase(
            context.always_on_up,
            context.always_on_wanted,
        )),
        line: since_line(context),
        menu_line,
        spoken,
        tooltip: format!("{TOOLTIP_PREFIX}{phrase}"),
    }
}
