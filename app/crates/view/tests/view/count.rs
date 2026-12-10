//! what the count of runners up counts: the slots of the always-on pools. A running
//! on-demand runner is not in the count and appears in the context line, and a count in
//! that line never breaks from the word after it.

use marshal_cli::agent::snapshot::Snapshot;
use marshal_cli::github_status::GithubStatus;
use marshal_view::{
    Action, BannerKind, Clock, Connection, GithubFeed, IconState, Input, MACOS, Tracker, View,
    build,
};
use serde_json::{Value, json};

use crate::support::*;

const NO_BREAK: char = '\u{a0}';
const SECOND: u64 = 1_000;

/// an on-demand pool with `up` runners running.
fn on_demand_pool(name: &str, up: u32) -> Value {
    json!({
        "name": name,
        "repository": "owner/app",
        "state": "running",
        "has_token": true,
        "runners_up": up,
        "slots": 1,
        "runners": [],
        "on_demand": { "name": format!("{name}-set"), "state": "listening" }
    })
}

/// the snapshot's pools with `pool` added, and the agent's totals keeping the sums they
/// are on the wire: every pool, on-demand ones included.
fn add_pool(value: &mut Value, pool: Value) {
    value["runners_up"] =
        json!(value["runners_up"].as_u64().unwrap() + pool["runners_up"].as_u64().unwrap());
    value["runners_wanted"] =
        json!(value["runners_wanted"].as_u64().unwrap() + pool["slots"].as_u64().unwrap());
    value["pools"].as_array_mut().unwrap().push(pool);
}

/// a fixture with an on-demand pool of `up` running runners added to its pools.
fn with_on_demand(fixture: &str, up: u32) -> Snapshot {
    patched(fixture, |value| add_pool(value, on_demand_pool("od", up)))
}

/// the fixture's pools replaced by one on-demand pool with `up` running runners: a host
/// with only on-demand pools.
fn only_on_demand(fixture: &str, up: u32) -> Snapshot {
    patched(fixture, |value| {
        value["pools"] = json!([on_demand_pool("od", up)]);
        value["runners_up"] = json!(up);
        value["runners_wanted"] = json!(1);
    })
}

fn line_of(view: &View) -> &str {
    &list(view).header.line
}

/// the phrase surfaces keep ordinary spaces, whatever the line does.
#[track_caller]
fn assert_plain_spaces(view: &View) {
    for text in [
        &view.tooltip,
        &view.menu.summary,
        &view.summary.menu_line,
        &view.summary.spoken,
        &view.summary.heading,
    ] {
        assert!(!text.contains(NO_BREAK), "{text:?}");
    }
}

/// no count in `line` is followed by a plain space and its word.
#[track_caller]
fn assert_counts_held(line: &str) {
    let words = [
        "pool",
        "skipped",
        "on-demand",
        "running job",
        "runner",
        "times",
    ];
    let chars: Vec<char> = line.chars().collect();
    for (at, pair) in chars.windows(2).enumerate() {
        let after: String = chars[at + 2..].iter().collect();
        assert!(
            !(pair[0].is_ascii_digit()
                && pair[1] == ' '
                && words.iter().any(|word| after.starts_with(word))),
            "a count breaks from its word in {line:?}"
        );
    }
}

/// the view of `snapshot` with the recorded GitHub status, which marks two runners of
/// `running` busy.
fn view_with_jobs(snapshot: &Snapshot) -> View {
    let status: GithubStatus =
        serde_json::from_value(load_json("github/running")).expect("a github value");
    let feed = GithubFeed::Live {
        opened_ms: at(3, 50, 0),
        status: Some(&status),
    };
    build(&Input::new(Connection::Connected, Some(snapshot), now()).github(feed))
}

#[test]
fn the_count_is_of_the_always_on_slots_and_leaves_running_on_demand_runners_out() {
    // always-on: 3 of 6 up; five on-demand runners run beside them
    let snapshot = with_on_demand("running", 5);
    let view = view_of(&snapshot);
    assert_eq!(view.summary.heading, "3 of 6 runners up");
    assert_one_phrase(&view, "3 of 6 runners up");
    assert_eq!(view.icon, IconState::SomeNotUp);

    // every always-on slot up, and more on-demand runners than the slots: the count
    // stays at the slots and reads all up
    let snapshot = patched("all_up", |value| {
        add_pool(value, on_demand_pool("od", 4));
    });
    let view = view_of(&snapshot);
    assert_eq!(view.summary.heading, "All 3 runners up");
    assert_one_phrase(&view, "all 3 runners up");
    assert_eq!(view.icon, IconState::AllUp);
}

#[test]
fn an_on_demand_pool_adds_no_slots_to_what_is_wanted() {
    let view = view_of(&with_on_demand("all_up", 0));
    assert_eq!(view.summary.heading, "All 3 runners up");
    assert_one_phrase(&view, "all 3 runners up");
    assert_eq!(view.icon, IconState::AllUp);
}

#[test]
fn running_on_demand_runners_are_in_the_context_line_after_the_pools() {
    let two = view_of(&with_on_demand("running", 2));
    assert_eq!(
        line_of(&two),
        "Running since today 03:15 · 4\u{a0}pools, 1\u{a0}skipped · 2\u{a0}on-demand runners running"
    );
    let one = view_of(&with_on_demand("running", 1));
    assert_eq!(
        line_of(&one),
        "Running since today 03:15 · 4\u{a0}pools, 1\u{a0}skipped · 1\u{a0}on-demand runner running"
    );
    assert_plain_spaces(&two);
    assert_plain_spaces(&one);
}

#[test]
fn the_on_demand_count_comes_before_the_running_jobs() {
    let view = view_with_jobs(&with_on_demand("running", 2));
    let line = line_of(&view);
    assert!(
        line.ends_with(" · 2\u{a0}on-demand runners running · 2\u{a0}running jobs"),
        "{line}"
    );
    // the announcement adds the jobs after the menu's line, with a plain space
    assert_eq!(
        view.summary.spoken,
        format!("{} · 2 running jobs", view.summary.menu_line)
    );
    assert_plain_spaces(&view);
}

#[test]
fn a_zero_on_demand_count_is_left_out() {
    // an on-demand pool with no runner up, and a host with none at all
    for snapshot in [with_on_demand("running", 0), load("running")] {
        let view = view_of(&snapshot);
        assert!(!line_of(&view).contains("on-demand"), "{}", line_of(&view));
    }
    // the Windows recording has six on-demand pools, none with a runner up
    let view = view_of(&load("on_demand"));
    assert!(!line_of(&view).contains("on-demand"), "{}", line_of(&view));
}

#[test]
fn a_starting_line_carries_the_on_demand_count_and_a_stop_does_not() {
    let starting = patched("resuming", |value| {
        add_pool(value, on_demand_pool("od", 2));
    });
    assert_eq!(
        line_of(&view_of(&starting)),
        "Starting since today 03:52 · 4\u{a0}pools · 2\u{a0}on-demand runners running"
    );
    for fixture in [
        "stopping",
        "quitting",
        "stopped_by_you",
        "stopped_restart_limit",
    ] {
        let snapshot = with_on_demand(fixture, 2);
        let view = view_of(&snapshot);
        assert!(
            !line_of(&view).contains("on-demand"),
            "{fixture}: {}",
            line_of(&view)
        );
    }
}

#[test]
fn every_count_in_the_context_line_holds_to_its_word() {
    let drain = patched("running", |value| {
        add_pool(value, on_demand_pool("od", 2));
        value["agent"]["update"] = json!({
            "version": "1.4.0", "waiting": 2, "deadline": at(9, 15, 0), "pid": 4242
        });
    });
    for (name, snapshot) in [
        ("on-demand runners and jobs", with_on_demand("running", 2)),
        ("a restart limit", load("stopped_restart_limit")),
        ("a drain", drain),
        ("waiting for docker", load("waiting_for_docker")),
    ] {
        let view = view_with_jobs(&snapshot);
        let line = line_of(&view);
        assert!(line.contains(NO_BREAK), "{name}: {line}");
        assert_counts_held(line);
        assert_plain_spaces(&view);
    }
}

#[test]
fn a_host_with_only_on_demand_pools_reads_no_runners_up() {
    for up in [0, 1] {
        let view = view_of(&only_on_demand("running", up));
        assert_eq!(view.summary.heading, "No runners up");
        assert_one_phrase(&view, "no runners up");
        // nothing is counted, so the glyph is not all up
        assert_eq!(view.icon, IconState::SomeNotUp);
    }
    let view = view_of(&only_on_demand("running", 1));
    assert!(line_of(&view).ends_with(" · 1\u{a0}on-demand runner running"));
    // its starting, stopping and quitting phrases follow the rule for nothing to count
    for (fixture, phrase) in [
        ("resuming", "starting"),
        ("stopping", "stopping"),
        ("quitting", "quitting"),
    ] {
        let view = view_of(&only_on_demand(fixture, 1));
        assert_one_phrase(&view, phrase);
    }
}

#[test]
fn a_running_on_demand_runner_still_means_a_job_may_be_running() {
    let snapshot = only_on_demand("running", 1);
    let view = view_of(&snapshot);
    let stop = menu_item(&view, &Action::StopAll);
    assert_eq!(
        stop.confirmation.as_ref().unwrap().body,
        "Any job running on them fails."
    );
    let quit = menu_item(&view, &Action::Quit);
    assert_eq!(
        quit.confirmation.as_ref().unwrap().body,
        "Its runners stop, and any job running on them fails."
    );
    // with none running, the questions do not mention jobs
    let idle = view_of(&only_on_demand("running", 0));
    assert_eq!(
        menu_item(&idle, &Action::StopAll)
            .confirmation
            .as_ref()
            .unwrap()
            .body,
        "They stay stopped until you choose Start All."
    );

    let stopping = view_of(&only_on_demand("stopping", 1));
    let banner = stopping
        .banners()
        .iter()
        .find(|banner| banner.kind == BannerKind::Stopping)
        .expect("a stopping banner");
    assert_eq!(banner.lines, ["Up to 30 s. Any job running on them fails."]);
    let quitting = view_of(&only_on_demand("quitting", 1));
    let banner = quitting
        .banners()
        .iter()
        .find(|banner| banner.kind == BannerKind::Quitting)
        .expect("a quitting banner");
    assert_eq!(
        banner.lines[0],
        "Stopping all runners first: up to 30 s. Any job running on them fails."
    );
}

#[test]
fn the_settled_count_follows_the_always_on_runners_only() {
    let step = |tracker: &mut Tracker, snapshot: &Snapshot, offset_s: u64| {
        let clock = Clock::new(at(3, 52, 0) + offset_s * SECOND, 0);
        tracker.update(Input::new(Connection::Connected, Some(snapshot), clock))
    };
    // three always-on slots up and none on demand; then two of the three fall while two
    // on-demand runners start, so the total stays at three and only the always-on count falls
    let both = with_on_demand("all_up", 0);
    let fallen = patched("all_up", |value| {
        value["runners_up"] = json!(1);
        value["pools"][0]["runners_up"] = json!(0);
        add_pool(value, on_demand_pool("od", 2));
    });
    let mut tracker = Tracker::new();
    assert_eq!(
        step(&mut tracker, &both, 0).view.tooltip,
        "Marshal: all 3 runners up"
    );
    let held = step(&mut tracker, &fallen, 10);
    assert_eq!(held.view.summary.heading, "1 of 3 runners up");
    assert_eq!(held.view.tooltip, "Marshal: all 3 runners up");
    assert_eq!(held.view.icon, IconState::AllUp);
    let settled = step(&mut tracker, &fallen, 10 + 30);
    assert_eq!(settled.view.tooltip, "Marshal: 1 of 3 runners up");
    assert_eq!(settled.view.icon, IconState::SomeNotUp);

    // on-demand runners starting and stopping do not move the settled count
    let mut tracker = Tracker::new();
    step(&mut tracker, &both, 0);
    let busy = with_on_demand("all_up", 3);
    let update = step(&mut tracker, &busy, 5);
    assert_eq!(update.view.tooltip, "Marshal: all 3 runners up");
    assert!(
        update.announced.messages.is_empty(),
        "{:?}",
        update.announced.messages
    );
}

#[test]
fn the_recorded_windows_host_counts_its_always_on_pool_and_runs_no_on_demand_runner() {
    let view = view_of(&load("on_demand"));
    assert_eq!(view.summary.heading, "1 of 1 runners up");
    assert_one_phrase(&view, "1 of 1 runners up");
    assert!(!line_of(&view).contains("on-demand"));
    // the always-on pool is all up and the listeners stay out of the glyph until they
    // have their own state
    assert_eq!(view.icon, IconState::AllUp);
}

#[test]
fn the_recorded_mac_host_counts_one_of_two_and_names_its_on_demand_runner() {
    let snapshot = load("on_demand_mac");
    let view = build(&Input::new(Connection::Connected, Some(&snapshot), now()).words(MACOS));
    assert_eq!(view.summary.heading, "1 of 2 runners up");
    assert_one_phrase(&view, "1 of 2 runners up");
    assert_eq!(
        line_of(&view),
        "Running since today 03:15 · 3\u{a0}pools · 1\u{a0}on-demand runner running"
    );
    assert_eq!(view.icon, IconState::SomeNotUp);
    // the running on-demand runner is a row on its pool's card
    let card = &list(&view).pools[0];
    assert_eq!(card.name, "vm");
    assert_eq!(card.runners.len(), 1);
    assert_eq!(card.runners[0].name, "Runner 1");
    assert_eq!(card.runners[0].state, "VM running");
    assert!(card.on_demand.is_some());
}

#[test]
fn a_snapshot_that_leaves_pools_out_counts_only_the_listed_ones() {
    // the agent left a pool of three slots out to fit, so the listed pools are all up
    // while the agent's own totals still want six: the count does not fall back to them
    let snapshot = patched("all_up", |value| {
        value["runners_wanted"] = json!(6);
        value["omitted"] = json!({ "pools": 1 });
    });
    let view = view_of(&snapshot);
    assert_eq!(view.summary.heading, "All 3 runners up");
    assert_one_phrase(&view, "all 3 runners up");
    assert_eq!(view.icon, IconState::AllUp);
}

#[test]
fn a_pool_still_marked_on_demand_while_its_cleanup_waits_counts_as_on_demand() {
    // an edit that removed `scale_set` leaves the pool marked on demand until its
    // listener's cleanup is confirmed: its slot stays out of the count and its runner
    // is an on-demand runner
    let snapshot = patched("all_up", |value| {
        let mut pool = on_demand_pool("od", 1);
        pool["on_demand"]["cleanup_incomplete"] = json!(true);
        add_pool(value, pool);
    });
    let view = view_of(&snapshot);
    assert_eq!(view.summary.heading, "All 3 runners up");
    assert!(
        line_of(&view).ends_with(" · 1\u{a0}on-demand runner running"),
        "{}",
        line_of(&view)
    );
}

#[test]
fn the_settled_count_never_exceeds_slots_an_edit_took_away() {
    // the settle holds the highest count of the last 30 s, and removing the pool of two
    // slots lowers what is wanted at once
    let both = load("all_up");
    let fewer = patched("all_up", |value| {
        value["pools"].as_array_mut().unwrap().remove(0);
        value["runners_up"] = json!(1);
        value["runners_wanted"] = json!(1);
    });
    let mut tracker = Tracker::new();
    tracker.update(Input::new(
        Connection::Connected,
        Some(&both),
        Clock::new(at(3, 52, 0), 0),
    ));
    for offset_s in [5, 20, 31] {
        let clock = Clock::new(at(3, 52, 0) + offset_s * SECOND, 0);
        let view = tracker
            .update(Input::new(Connection::Connected, Some(&fewer), clock))
            .view;
        assert_eq!(view.tooltip, "Marshal: 1 of 1 runners up", "{offset_s} s");
        assert_eq!(view.menu.summary, "1 of 1 runners up", "{offset_s} s");
        assert_eq!(view.icon, IconState::AllUp, "{offset_s} s");
    }
}

#[test]
fn absurd_counts_saturate_instead_of_overflowing() {
    let snapshot = patched("all_up", |value| {
        for pool in value["pools"].as_array_mut().unwrap() {
            pool["runners_up"] = json!(u32::MAX);
            pool["slots"] = json!(u32::MAX);
        }
    });
    let view = view_of(&snapshot);
    assert_eq!(view.summary.heading, "All 4294967295 runners up");
}

#[test]
fn runners_above_a_pools_slots_are_not_counted() {
    // an edit lowered the pool of two slots to one while both runners still run
    let snapshot = patched("all_up", |value| value["pools"][0]["slots"] = json!(1));
    let view = view_of(&snapshot);
    assert_eq!(view.summary.heading, "All 2 runners up");
    assert_one_phrase(&view, "all 2 runners up");
    assert_eq!(view.icon, IconState::AllUp);
    // the agent's total still counts all three, so the questions still mention jobs
    let stop = menu_item(&view, &Action::StopAll);
    assert_eq!(
        stop.confirmation.as_ref().unwrap().body,
        "Any job running on them fails."
    );
    let stopping = view_of(&patched("stopping", |value| {
        value["pools"][0]["slots"] = json!(1);
    }));
    assert_one_phrase(&stopping, "stopping, 2 of 5 runners up");
}

#[test]
fn a_surplus_in_one_pool_does_not_hide_a_missing_runner_in_another() {
    // the pool of two slots runs three runners, and the pool of one has none up
    let snapshot = patched("all_up", |value| {
        value["pools"][0]["runners_up"] = json!(3);
        value["pools"][1]["runners_up"] = json!(0);
    });
    let view = view_of(&snapshot);
    assert_eq!(view.summary.heading, "2 of 3 runners up");
    assert_one_phrase(&view, "2 of 3 runners up");
    assert_eq!(view.icon, IconState::SomeNotUp);
}
