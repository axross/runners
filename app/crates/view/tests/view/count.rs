//! what the count of runners up counts: the slots of the always-on pools. A running
//! on-demand runner is not in the count and appears in the context line, and a count in
//! that line never breaks from the word after it; a listener that does not listen is
//! named or counted after it, and settles over 30 s as the count does. A host with only
//! on-demand pools counts its listeners instead.

use marshal_cli::agent::snapshot::Snapshot;
use marshal_cli::github_status::GithubStatus;
use marshal_view::{
    Action, BannerKind, Cause, Clock, Connection, GithubFeed, IconState, Input, MACOS, Tracker,
    Update, View, build,
};
use serde_json::{Value, json};

use crate::support::*;

const NO_BREAK: char = '\u{a0}';
const SECOND: u64 = 1_000;

/// the longest text the Windows tooltip shows whole, in UTF-16 units.
const TOOLTIP_UNITS: usize = 127;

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
    // the Windows recording has six on-demand pools, none with a runner up; five of
    // their listeners do not listen, which the line says in its own clause
    let view = view_of(&load("on_demand"));
    assert!(
        !line_of(&view).contains("on-demand runner"),
        "{}",
        line_of(&view)
    );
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
    assert!(!line_of(&view).contains("on-demand runner"));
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

/// an on-demand pool with no runner up whose listener is in `listener`.
fn pool(name: &str, listener: &str) -> Value {
    let mut pool = on_demand_pool(name, 0);
    pool["on_demand"]["state"] = json!(listener);
    pool
}

/// `all_up`, whose always-on pools hold 3 slots, with the pools `added` after them.
fn host_with(added: Vec<Value>) -> Snapshot {
    patched("all_up", |value| {
        let pools = value["pools"].as_array_mut().unwrap();
        pools.extend(added);
        let slots: u64 = pools
            .iter()
            .map(|pool| pool["slots"].as_u64().unwrap())
            .sum();
        value["runners_wanted"] = json!(slots);
    })
}

/// `all_up` with four always-on slots, the pools named in `not_listening` not listening
/// and `listening` listening.
fn mixed_host(not_listening: &[&str], listening: &[&str]) -> Snapshot {
    let mut snapshot = host_with(
        not_listening
            .iter()
            .map(|name| pool(name, "stopped"))
            .chain(listening.iter().map(|name| pool(name, "listening")))
            .collect(),
    );
    // a fourth always-on slot, up
    snapshot.pools[1].slots = 2;
    snapshot.pools[1].runners_up = 2;
    snapshot.runners_up = 4;
    snapshot
}

/// the context line of a running host of `pools` pools, with `clause` after the pools.
#[track_caller]
fn assert_line(view: &View, pools: u32, clause: &str) {
    let clause = if clause.is_empty() {
        String::new()
    } else {
        format!(" · {clause}")
    };
    assert_eq!(
        line_of(view),
        format!("Running since today 03:15 · {pools}\u{a0}pools{clause}")
    );
}

fn units(view: &View) -> usize {
    view.tooltip.encode_utf16().count()
}

/// the same state, shown on a Mac: the words differ, the phrase does not.
fn on_mac(snapshot: &Snapshot) -> View {
    build(&Input::new(Connection::Connected, Some(snapshot), now()).words(MACOS))
}

fn step(tracker: &mut Tracker, snapshot: &Snapshot, offset_s: u64) -> Update {
    let clock = Clock::new(at(3, 52, 0) + offset_s * SECOND, 0);
    tracker.update(Input::new(Connection::Connected, Some(snapshot), clock))
}

/// the snapshot with the listener of its on-demand pool `name` in `state`.
fn listener_in(snapshot: &Snapshot, name: &str, state: &str) -> Snapshot {
    let mut snapshot = snapshot.clone();
    let pool = snapshot
        .pools
        .iter_mut()
        .find(|pool| pool.name == name)
        .unwrap();
    pool.on_demand.as_mut().unwrap().state = state.to_string();
    snapshot
}

#[test]
fn one_pool_not_listening_is_named_in_the_phrase_the_line_and_the_glyph() {
    let snapshot = mixed_host(&["ci-large"], &["ci-small"]);
    let view = view_of(&snapshot);
    assert_eq!(view.summary.heading, "All 4 runners up");
    assert_one_phrase(&view, "all 4 runners up, ci-large not listening");
    assert_eq!(view.icon, IconState::SomeNotUp);
    assert_line(&view, 4, "ci-large not listening");
    // the pools of a host with the one on-demand pool read the same
    let view = view_of(&mixed_host(&["ci-large"], &[]));
    assert_line(&view, 3, "ci-large not listening");
}

#[test]
fn two_pools_not_listening_are_named_in_the_order_the_snapshot_lists_them() {
    // listed out of alphabetical order, and read through the settle as well
    let snapshot = mixed_host(&["ci-small", "ci-large"], &[]);
    let view = view_of(&snapshot);
    assert_one_phrase(
        &view,
        "all 4 runners up, ci-small and ci-large not listening",
    );
    assert_line(&view, 4, "ci-small and ci-large not listening");
    assert_eq!(view.icon, IconState::SomeNotUp);
    let settled = step(&mut Tracker::new(), &snapshot, 0).view;
    assert_one_phrase(
        &settled,
        "all 4 runners up, ci-small and ci-large not listening",
    );
}

#[test]
fn two_pools_with_64_character_names_are_counted() {
    let (first, second) = ("a".repeat(64), "b".repeat(64));
    let view = view_of(&mixed_host(&[&first, &second], &[]));
    assert_one_phrase(&view, "all 4 runners up, 2 on-demand pools not listening");
    assert_line(&view, 4, "2\u{a0}on-demand pools not listening");
    assert!(units(&view) <= TOOLTIP_UNITS);
}

#[test]
fn three_or_more_pools_are_always_counted() {
    let view = view_of(&mixed_host(&["a", "b", "c"], &[]));
    assert_one_phrase(&view, "all 4 runners up, 3 on-demand pools not listening");
    assert_line(&view, 5, "3\u{a0}on-demand pools not listening");
    let view = view_of(&mixed_host(&["a", "b", "c", "d"], &[]));
    assert_one_phrase(&view, "all 4 runners up, 4 on-demand pools not listening");
}

#[test]
fn the_pools_are_named_while_the_tooltip_holds_127_units_and_counted_beyond() {
    // "Marshal: all 4 runners up, " and " not listening" take 41 units
    let named = |names: &[&str]| view_of(&mixed_host(names, &[]));

    let at_the_limit = "a".repeat(86);
    let view = named(&[&at_the_limit]);
    assert_eq!(units(&view), TOOLTIP_UNITS);
    assert_one_phrase(
        &view,
        &format!("all 4 runners up, {at_the_limit} not listening"),
    );
    let over = "a".repeat(87);
    let view = named(&[&over]);
    assert_one_phrase(&view, "all 4 runners up, 1 on-demand pool not listening");
    assert_line(&view, 3, "1\u{a0}on-demand pool not listening");

    // two names take their own lengths and " and "
    let (first, at_the_limit) = ("a".repeat(64), "b".repeat(17));
    let view = named(&[&first, &at_the_limit]);
    assert_eq!(units(&view), TOOLTIP_UNITS);
    assert_one_phrase(
        &view,
        &format!("all 4 runners up, {first} and {at_the_limit} not listening"),
    );
    assert_eq!(
        line_of(&view),
        format!(
            "Running since today 03:15 · 4\u{a0}pools · {first} and {at_the_limit} not listening"
        )
    );
    let over = "b".repeat(18);
    let view = named(&[&first, &over]);
    assert_one_phrase(&view, "all 4 runners up, 2 on-demand pools not listening");
}

#[test]
fn the_limit_counts_utf16_units_not_characters() {
    // 85 characters, one of them outside the Basic Multilingual Plane: 86 units
    let fits = format!("{}😀", "a".repeat(84));
    let view = view_of(&mixed_host(&[&fits], &[]));
    assert_eq!(units(&view), TOOLTIP_UNITS);
    assert!(view.tooltip.contains(&fits));
    // one more character: 87 units
    let over = format!("{}😀", "a".repeat(85));
    let view = view_of(&mixed_host(&[&over], &[]));
    assert_one_phrase(&view, "all 4 runners up, 1 on-demand pool not listening");
}

#[test]
fn a_longer_count_phrase_leaves_less_room_for_names() {
    // "3 of 4 runners up" is one unit longer than "all 4 runners up"
    let mut snapshot = mixed_host(&["ci-large"], &[]);
    snapshot.pools[1].runners_up = 1;
    let view = view_of(&snapshot);
    assert_eq!(view.summary.heading, "3 of 4 runners up");
    assert_one_phrase(&view, "3 of 4 runners up, ci-large not listening");
    assert_eq!(view.icon, IconState::SomeNotUp);
    assert_line(&view, 3, "ci-large not listening");

    // 64 and 17 characters fit after "all 4 runners up" and not after "3 of 4 runners up"
    let (first, second) = ("a".repeat(64), "b".repeat(16));
    let mut snapshot = mixed_host(&[&first, &second], &[]);
    snapshot.pools[1].runners_up = 1;
    assert_one_phrase(
        &view_of(&snapshot),
        &format!("3 of 4 runners up, {first} and {second} not listening"),
    );
    let second = "b".repeat(17);
    let mut snapshot = mixed_host(&[&first, &second], &[]);
    snapshot.pools[1].runners_up = 1;
    assert_one_phrase(
        &view_of(&snapshot),
        "3 of 4 runners up, 2 on-demand pools not listening",
    );
}

#[test]
fn a_skipped_on_demand_pool_counts_as_not_listening_and_is_named() {
    let mut skipped = pool("ci-large", "listening");
    skipped["state"] = json!("skipped");
    skipped["reason"] = json!("repositories[2]: no token.");
    let view = view_of(&host_with(vec![skipped]));
    assert_one_phrase(&view, "all 3 runners up, ci-large not listening");
    assert_eq!(view.icon, IconState::SomeNotUp);
    assert_eq!(
        line_of(&view),
        "Running since today 03:15 · 3\u{a0}pools, 1\u{a0}skipped · ci-large not listening"
    );
}

#[test]
fn every_listener_state_but_listening_is_not_listening() {
    for state in [
        "another_listener",
        "rejected",
        "store_error",
        "backing_off",
        "stopped",
        "a_state_this_version_does_not_know",
    ] {
        let view = view_of(&host_with(vec![pool("ci-large", state)]));
        assert_one_phrase(&view, "all 3 runners up, ci-large not listening");
        assert_eq!(view.icon, IconState::SomeNotUp, "{state}");
    }
    let view = view_of(&host_with(vec![pool("ci-large", "listening")]));
    assert_one_phrase(&view, "all 3 runners up");
}

#[test]
fn every_listener_listening_reads_all_up() {
    let view = view_of(&mixed_host(&[], &["ci-large", "ci-small"]));
    assert_eq!(view.summary.heading, "All 4 runners up");
    assert_one_phrase(&view, "all 4 runners up");
    assert_eq!(view.icon, IconState::AllUp);
    assert_line(&view, 4, "");
}

#[test]
fn the_phrase_reads_the_same_on_a_mac() {
    for snapshot in [
        mixed_host(&["ci-large"], &["ci-small"]),
        mixed_host(&["ci-large", "ci-small"], &[]),
        mixed_host(&["a", "b", "c"], &[]),
        mixed_host(&[&"a".repeat(64), &"b".repeat(64)], &[]),
    ] {
        let windows = view_of(&snapshot);
        let mac = on_mac(&snapshot);
        assert_eq!(mac.tooltip, windows.tooltip);
        assert_eq!(mac.summary.menu_line, windows.summary.menu_line);
        assert_eq!(mac.summary.spoken, windows.summary.spoken);
        assert_eq!(line_of(&mac), line_of(&windows));
        assert_eq!(mac.icon, IconState::SomeNotUp);
    }
}

#[test]
fn the_recorded_windows_host_counts_the_five_listeners_that_do_not_listen() {
    let snapshot = load("on_demand");
    let windows = view_of(&snapshot);
    assert_one_phrase(
        &windows,
        "1 of 1 runners up, 5 on-demand pools not listening",
    );
    assert_line(&windows, 7, "5\u{a0}on-demand pools not listening");
    // the always-on pool is up, so only the listeners keep the glyph from all up
    assert_eq!(windows.icon, IconState::SomeNotUp);
    assert_eq!(on_mac(&snapshot).tooltip, windows.tooltip);
}

#[test]
fn the_recorded_mac_host_with_listeners_listening_reads_as_before() {
    let snapshot = load("on_demand_mac");
    let view = on_mac(&snapshot);
    assert_one_phrase(&view, "1 of 2 runners up");
    assert!(!line_of(&view).contains("not listening"));
}

#[test]
fn the_longest_running_line_puts_the_listener_clause_between_the_pools_and_the_jobs() {
    // the recorded host has a skipped on-demand pool and a listening one running two
    // runners, beside three always-on slots that are up
    let snapshot = load("listener_not_listening");
    let status: GithubStatus =
        serde_json::from_value(load_json("github/running")).expect("a github value");
    let feed = GithubFeed::Live {
        opened_ms: at(3, 50, 0),
        status: Some(&status),
    };
    let view = build(&Input::new(Connection::Connected, Some(&snapshot), now()).github(feed));
    assert_eq!(
        line_of(&view),
        "Running since today 03:15 · 4\u{a0}pools, 1\u{a0}skipped · ci-large not listening · 2\u{a0}on-demand runners running · 2\u{a0}running jobs"
    );
    assert_eq!(view.summary.heading, "All 3 runners up");
    assert_eq!(
        view.tooltip,
        "Marshal: all 3 runners up, ci-large not listening"
    );
    assert_eq!(
        view.summary.spoken,
        "All 3 runners up, ci-large not listening · 2 running jobs"
    );
    assert_eq!(view.icon, IconState::SomeNotUp);
}

#[test]
fn only_the_plain_running_state_takes_the_clause() {
    let not_listening = host_with(vec![pool("ci-large", "stopped")]);
    let phrase_and_line = |snapshot: &Snapshot| {
        let view = view_of(snapshot);
        (view.tooltip.clone(), line_of(&view).to_string(), view.icon)
    };
    let without_clause = |snapshot: &Snapshot| {
        let (tooltip, line, _) = phrase_and_line(snapshot);
        assert!(!tooltip.contains("not listening"), "{tooltip}");
        assert!(!line.contains("not listening"), "{line}");
    };

    // a drain, which keeps the glyph of the count and listeners
    let drain = patched("all_up", |value| {
        value["pools"]
            .as_array_mut()
            .unwrap()
            .push(pool("ci-large", "stopped"));
        value["agent"]["update"] = json!({
            "version": "1.4.0", "waiting": 2, "deadline": at(9, 15, 0), "pid": 4242
        });
    });
    without_clause(&drain);
    assert_eq!(
        view_of(&drain).tooltip,
        "Marshal: updating to 1.4.0: waiting for 2 runners to finish"
    );
    assert_eq!(view_of(&drain).icon, IconState::SomeNotUp);

    // a restart after a failure, with an always-on pool that is up
    let restarting = patched("all_up", |value| {
        value["pools"]
            .as_array_mut()
            .unwrap()
            .push(pool("ci-large", "stopped"));
        value["agent"]["restart_due"] = json!(at(3, 52, 0));
    });
    without_clause(&restarting);
    assert_eq!(
        view_of(&restarting).tooltip,
        "Marshal: restarting after a failure"
    );

    // waiting for Docker, with every pool waiting
    let waiting = patched("waiting_for_docker", |value| {
        value["pools"]
            .as_array_mut()
            .unwrap()
            .push(pool("ci-large", "stopped"));
        for pool in value["pools"].as_array_mut().unwrap() {
            pool["state"] = json!("waiting_for_docker");
        }
    });
    without_clause(&waiting);

    // starting, stopping, quitting and a stop
    for fixture in ["resuming", "stopping", "quitting", "stopped_by_you"] {
        let snapshot = patched(fixture, |value| {
            value["pools"]
                .as_array_mut()
                .unwrap()
                .push(pool("ci-large", "stopped"));
        });
        without_clause(&snapshot);
    }

    // and the plain running state does
    let (tooltip, line, icon) = phrase_and_line(&not_listening);
    assert!(tooltip.ends_with("ci-large not listening"), "{tooltip}");
    assert!(line.ends_with("ci-large not listening"), "{line}");
    assert_eq!(icon, IconState::SomeNotUp);
}

#[test]
fn the_glyphs_are_the_same_five() {
    // adding a sixth shape fails to compile here
    for icon in [
        IconState::AllUp,
        IconState::SomeNotUp,
        IconState::Stopped,
        IconState::StoppedByError,
        IconState::NotInControl,
    ] {
        match icon {
            IconState::AllUp
            | IconState::SomeNotUp
            | IconState::Stopped
            | IconState::StoppedByError
            | IconState::NotInControl => {}
        }
    }
}

#[test]
fn a_listener_that_stops_listening_shows_on_the_icon_after_30_s_and_in_the_window_at_once() {
    let listening = mixed_host(&[], &["ci-large"]);
    let fallen = listener_in(&listening, "ci-large", "backing_off");
    let mut tracker = Tracker::new();
    let first = step(&mut tracker, &listening, 0);
    assert_one_phrase(&first.view, "all 4 runners up");
    assert_eq!(first.view.icon, IconState::AllUp);

    let after_10 = step(&mut tracker, &fallen, 10);
    // the window's line follows the state at once
    assert_line(&after_10.view, 3, "ci-large not listening");
    // the icon, tooltip, menu and announcement hold what the last 30 s showed
    assert_one_phrase(&after_10.view, "all 4 runners up");
    assert_eq!(after_10.view.icon, IconState::AllUp);
    assert_eq!(
        after_10.announced.recheck_at_ms,
        Some(at(3, 52, 0) + 40 * SECOND)
    );

    let before = step(&mut tracker, &fallen, 40 - 1);
    assert_one_phrase(&before.view, "all 4 runners up");
    assert_eq!(before.view.icon, IconState::AllUp);

    let settled = step(&mut tracker, &fallen, 40);
    assert_one_phrase(&settled.view, "all 4 runners up, ci-large not listening");
    assert_eq!(settled.view.icon, IconState::SomeNotUp);
    assert_eq!(settled.announced.recheck_at_ms, None);
    // the announcement says the new phrase, once the 5 s since the last one allow it
    assert!(
        settled
            .announced
            .messages
            .contains(&"All 4 runners up, ci-large not listening".to_string()),
        "{:?}",
        settled.announced.messages
    );
    assert_eq!(
        line_of(&settled.view),
        line_of(&after_10.view),
        "the window's line did not wait"
    );
}

#[test]
fn a_listener_that_listens_again_shows_at_once() {
    let listening = mixed_host(&[], &["ci-large"]);
    let fallen = listener_in(&listening, "ci-large", "stopped");
    let mut tracker = Tracker::new();
    // the first observation is shown as it is
    let first = step(&mut tracker, &fallen, 0);
    assert_one_phrase(&first.view, "all 4 runners up, ci-large not listening");
    assert_eq!(first.view.icon, IconState::SomeNotUp);
    assert_eq!(first.announced.recheck_at_ms, None);

    let back = step(&mut tracker, &listening, 5);
    assert_one_phrase(&back.view, "all 4 runners up");
    assert_eq!(back.view.icon, IconState::AllUp);
    assert_line(&back.view, 3, "");
}

#[test]
fn a_listener_that_listens_again_within_30_s_never_shows_a_fall() {
    let listening = mixed_host(&[], &["ci-large"]);
    let fallen = listener_in(&listening, "ci-large", "backing_off");
    let mut tracker = Tracker::new();
    step(&mut tracker, &listening, 0);
    step(&mut tracker, &fallen, 10);
    step(&mut tracker, &listening, 20);
    for offset in [30, 45, 60, 120] {
        let update = step(&mut tracker, &listening, offset);
        assert_one_phrase(&update.view, "all 4 runners up");
        assert_eq!(update.view.icon, IconState::AllUp);
        assert_eq!(update.announced.recheck_at_ms, None, "{offset} s");
    }
}

#[test]
fn each_pool_settles_on_its_own_clock() {
    let both = mixed_host(&[], &["ci-large", "ci-small"]);
    let large = listener_in(&both, "ci-large", "stopped");
    let both_fallen = listener_in(&large, "ci-small", "stopped");
    let mut tracker = Tracker::new();
    step(&mut tracker, &both, 0);
    step(&mut tracker, &large, 10);
    let second = step(&mut tracker, &both_fallen, 20);
    assert_one_phrase(&second.view, "all 4 runners up");
    // two falls are pending, at 40 s and 50 s: the earlier one is asked for
    assert_eq!(
        second.announced.recheck_at_ms,
        Some(at(3, 52, 0) + 40 * SECOND)
    );
    // the first fall counts at 40 s, and the recheck asks for the second's at 50 s
    let first_settled = step(&mut tracker, &both_fallen, 40);
    assert_one_phrase(
        &first_settled.view,
        "all 4 runners up, ci-large not listening",
    );
    assert_eq!(
        first_settled.announced.recheck_at_ms,
        Some(at(3, 52, 0) + 50 * SECOND)
    );
    let both_settled = step(&mut tracker, &both_fallen, 50);
    assert_one_phrase(
        &both_settled.view,
        "all 4 runners up, ci-large and ci-small not listening",
    );
    assert_eq!(both_settled.announced.recheck_at_ms, None);
}

#[test]
fn a_stop_shows_at_once_and_forgets_the_listeners() {
    let listening = mixed_host(&[], &["ci-large"]);
    let fallen = listener_in(&listening, "ci-large", "stopped");
    let mut tracker = Tracker::new();
    step(&mut tracker, &listening, 0);
    step(&mut tracker, &fallen, 10);
    // the agent stops: nothing is held back
    let stopped = patched("stopped_by_you", |value| {
        value["pools"]
            .as_array_mut()
            .unwrap()
            .push(pool("ci-large", "stopped"));
    });
    let stopped = step(&mut tracker, &stopped, 12);
    assert_eq!(stopped.view.tooltip, "Marshal: stopped by you");
    // and it runs again with the listener not listening: the history is gone, so the
    // first observation is shown as it is
    let again = step(&mut tracker, &fallen, 14);
    assert_one_phrase(&again.view, "all 4 runners up, ci-large not listening");
    assert_eq!(again.view.icon, IconState::SomeNotUp);
}

#[test]
fn a_pool_that_leaves_the_snapshot_is_forgotten() {
    let listening = mixed_host(&[], &["ci-large"]);
    let fallen = listener_in(&listening, "ci-large", "stopped");
    let without = mixed_host(&[], &[]);
    let mut tracker = Tracker::new();
    step(&mut tracker, &listening, 0);
    step(&mut tracker, &fallen, 10);
    step(&mut tracker, &without, 15);
    // the pool comes back not listening: as a new pool it is shown as it is
    let back = step(&mut tracker, &fallen, 20);
    assert_one_phrase(&back.view, "all 4 runners up, ci-large not listening");
    assert_eq!(back.announced.recheck_at_ms, None);
}

#[test]
fn listeners_do_not_hold_the_count_nor_the_count_the_listeners() {
    // a runner falls while a listener rises: each settles by itself
    let start = patched("all_up", |value| {
        value["pools"]
            .as_array_mut()
            .unwrap()
            .push(pool("ci-large", "stopped"));
    });
    let mut changed = start.clone();
    changed.pools[0].runners_up = 1;
    changed = listener_in(&changed, "ci-large", "listening");
    let mut tracker = Tracker::new();
    let first = step(&mut tracker, &start, 0);
    assert_one_phrase(&first.view, "all 3 runners up, ci-large not listening");
    let update = step(&mut tracker, &changed, 5);
    // the count holds for 30 s and the listener's rise counts at once
    assert_one_phrase(&update.view, "all 3 runners up");
    assert_eq!(update.view.icon, IconState::AllUp);
    assert_eq!(update.view.summary.heading, "2 of 3 runners up");
}

#[test]
fn the_recheck_asks_for_the_earliest_of_a_listener_fall_and_a_count_fall() {
    let start = mixed_host(&[], &["ci-large"]);
    let listener_fell = listener_in(&start, "ci-large", "stopped");
    let mut both_fell = listener_fell.clone();
    both_fell.pools[1].runners_up = 1;
    // the listener falls at 5 s and the count at 15 s, so the listener's 35 s comes first
    let mut tracker = Tracker::new();
    step(&mut tracker, &start, 0);
    step(&mut tracker, &listener_fell, 5);
    let update = step(&mut tracker, &both_fell, 15);
    assert_eq!(
        update.announced.recheck_at_ms,
        Some(at(3, 52, 0) + 35 * SECOND)
    );
    // and the other way about: the count falls first
    let mut count_fell = start.clone();
    count_fell.pools[1].runners_up = 1;
    let mut both_fell = listener_in(&count_fell, "ci-large", "stopped");
    both_fell.pools[1].runners_up = 1;
    let mut tracker = Tracker::new();
    step(&mut tracker, &start, 0);
    step(&mut tracker, &count_fell, 5);
    let update = step(&mut tracker, &both_fell, 15);
    assert_eq!(
        update.announced.recheck_at_ms,
        Some(at(3, 52, 0) + 35 * SECOND)
    );
}

#[test]
fn the_line_names_or_counts_by_the_count_as_it_is_now_and_the_phrase_by_the_settled_one() {
    // "all 4 runners up" is one unit shorter than "3 of 4 runners up", so names of 64 and
    // 17 characters fit after it and not after the other
    let (first, second) = ("a".repeat(64), "b".repeat(17));
    let up = mixed_host(&[&first, &second], &[]);
    let mut down = up.clone();
    down.pools[1].runners_up = 1;
    let mut tracker = Tracker::new();
    step(&mut tracker, &up, 0);
    let held = step(&mut tracker, &down, 10);
    assert_eq!(held.view.summary.heading, "3 of 4 runners up");
    assert_one_phrase(
        &held.view,
        &format!("all 4 runners up, {first} and {second} not listening"),
    );
    assert_line(&held.view, 4, "2\u{a0}on-demand pools not listening");
    let settled = step(&mut tracker, &down, 10 + 30);
    assert_one_phrase(
        &settled.view,
        "3 of 4 runners up, 2 on-demand pools not listening",
    );
    assert_line(&settled.view, 4, "2\u{a0}on-demand pools not listening");
}

/// the fixture's pools replaced by on-demand pools with no runner up, each with its
/// listener in the state given: a host with only on-demand pools.
fn on_demand_host(fixture: &str, listeners: &[(&str, &str)]) -> Snapshot {
    on_demand_host_with(fixture, listeners, |_| {})
}

/// [`on_demand_host`], with `change` made to the snapshot after its pools.
fn on_demand_host_with(
    fixture: &str,
    listeners: &[(&str, &str)],
    change: impl FnOnce(&mut Value),
) -> Snapshot {
    patched(fixture, |value| {
        value["pools"] = json!(
            listeners
                .iter()
                .map(|(name, state)| pool(name, state))
                .collect::<Vec<_>>()
        );
        value["runners_up"] = json!(0);
        value["runners_wanted"] = json!(listeners.len());
        change(value);
    })
}

/// the running view of a host with only on-demand pools whose listeners, one per name,
/// do not listen.
fn none_listening(names: &[&str]) -> View {
    let listeners: Vec<(&str, &str)> = names.iter().map(|name| (*name, "stopped")).collect();
    view_of(&on_demand_host("running", &listeners))
}

/// two pools whose listeners listen, then the same with `ci-large` not listening.
const BOTH_LISTEN: [(&str, &str); 2] = [("ci-large", "listening"), ("ci-small", "listening")];
const LARGE_DOWN: [(&str, &str); 2] = [("ci-large", "stopped"), ("ci-small", "listening")];
const BOTH_DOWN: [(&str, &str); 2] = [("ci-large", "stopped"), ("ci-small", "stopped")];

/// the phrase of a state that starts with a pool's name: the tooltip, the menu's first
/// line and the announcement say it as written, without a capital.
#[track_caller]
fn assert_named_phrase(view: &View, phrase: &str) {
    assert_eq!(view.tooltip, format!("Marshal: {phrase}"));
    assert_eq!(view.menu.summary, phrase);
    assert_eq!(view.summary.menu_line, phrase);
    assert_eq!(view.summary.spoken, phrase);
}

#[test]
fn a_host_with_only_on_demand_pools_is_one_whose_every_listed_pool_is_on_demand() {
    let only = view_of(&on_demand_host("running", &BOTH_LISTEN));
    assert_eq!(only.summary.heading, "All on-demand pools listening");
    // a pool that is not on demand puts the always-on count back, the recorded host
    // among them
    for snapshot in [load("on_demand"), mixed_host(&[], &["ci-large"])] {
        let view = view_of(&snapshot);
        assert!(view.summary.heading.contains("runners up"), "{view:?}");
        assert!(!view.tooltip.contains("on-demand pools listening"));
    }
    // and a host with no pool listed has nothing to count
    let none = patched("running", |value| {
        value["pools"] = json!([]);
        value["runners_up"] = json!(0);
        value["runners_wanted"] = json!(0);
    });
    let view = view_of(&none);
    assert_eq!(view.summary.heading, "No runners up");
    assert_one_phrase(&view, "no runners up");
    assert_eq!(view.icon, IconState::SomeNotUp);
}

#[test]
fn the_recorded_windows_host_with_only_on_demand_pools_reads_all_listening() {
    let snapshot = load("on_demand_only");
    for view in [view_of(&snapshot), on_mac(&snapshot)] {
        assert_eq!(view.summary.heading, "All on-demand pools listening");
        assert_one_phrase(&view, "all on-demand pools listening");
        assert_eq!(
            line_of(&view),
            "Running since today 03:15 · 2\u{a0}pools · 1\u{a0}on-demand runner running"
        );
        assert_eq!(view.icon, IconState::AllUp);
        assert_plain_spaces(&view);
    }
}

#[test]
fn each_state_of_a_host_with_only_on_demand_pools_reads_as_settled() {
    // (fixture, listeners, heading, line, phrase, icon)
    let rows = [
        (
            "stopped_by_you",
            BOTH_DOWN,
            "0 of 2 on-demand pools listening",
            "Stopped by you since today 03:40",
            "stopped by you",
            IconState::Stopped,
        ),
        (
            "resuming",
            LARGE_DOWN,
            "1 of 2 on-demand pools listening",
            "Starting since today 03:52 · 2\u{a0}pools",
            "starting, 1 of 2 on-demand pools listening",
            IconState::SomeNotUp,
        ),
        (
            "stopping",
            LARGE_DOWN,
            "1 of 2 on-demand pools listening",
            "Stopping since today 03:52",
            "stopping, 1 of 2 on-demand pools listening",
            IconState::SomeNotUp,
        ),
    ];
    for (fixture, listeners, heading, line, phrase, icon) in rows {
        let view = view_of(&on_demand_host(fixture, &listeners));
        assert_eq!(view.summary.heading, heading, "{fixture}");
        assert_eq!(line_of(&view), line, "{fixture}");
        assert_one_phrase(&view, phrase);
        assert_eq!(view.icon, icon, "{fixture}");
        assert_plain_spaces(&view);
    }
}

#[test]
fn one_pool_not_listening_is_named_first_and_keeps_its_name_as_written() {
    let snapshot = on_demand_host("running", &LARGE_DOWN);
    let view = view_of(&snapshot);
    assert_eq!(view.summary.heading, "1 of 2 on-demand pools listening");
    assert_named_phrase(&view, "ci-large not listening");
    assert_eq!(
        view.tooltip, "Marshal: ci-large not listening",
        "the tooltip's prefix leaves the name as written"
    );
    assert_line(&view, 2, "ci-large not listening");
    assert_eq!(view.icon, IconState::SomeNotUp);
    // the Mac reads the same
    let mac = on_mac(&snapshot);
    assert_eq!(mac.tooltip, view.tooltip);
    assert_eq!(mac.summary.menu_line, view.summary.menu_line);
    assert_eq!(mac.summary.spoken, view.summary.spoken);
    // a name that starts in upper case, or with a digit, is as written too
    for name in ["CI-Large", "9-large"] {
        let view = view_of(&on_demand_host("running", &[(name, "stopped")]));
        assert_named_phrase(&view, &format!("{name} not listening"));
    }
}

#[test]
fn two_pools_not_listening_are_named_and_a_single_pool_has_the_same_heading_form() {
    let view = view_of(&on_demand_host("running", &BOTH_DOWN));
    assert_eq!(view.summary.heading, "0 of 2 on-demand pools listening");
    assert_named_phrase(&view, "ci-large and ci-small not listening");
    assert_line(&view, 2, "ci-large and ci-small not listening");
    assert_eq!(view.icon, IconState::SomeNotUp);
    // a single pool has the same heading form
    let one = view_of(&on_demand_host("running", &[("ci-large", "stopped")]));
    assert_eq!(one.summary.heading, "0 of 1 on-demand pools listening");
    assert_named_phrase(&one, "ci-large not listening");
}

#[test]
fn pools_are_counted_from_three_and_when_the_tooltip_would_be_cut() {
    // two 64-character names would be 156 units with "Marshal: " and the clause
    let (first, second) = ("a".repeat(64), "b".repeat(64));
    let view = none_listening(&[&first, &second]);
    assert_one_phrase(&view, "2 on-demand pools not listening");
    assert_line(&view, 2, "2\u{a0}on-demand pools not listening");
    assert_eq!(
        format!("Marshal: {first} and {second} not listening")
            .encode_utf16()
            .count(),
        156
    );

    let view = none_listening(&["a", "b", "c"]);
    assert_eq!(view.summary.heading, "0 of 3 on-demand pools listening");
    assert_one_phrase(&view, "3 on-demand pools not listening");
    assert_line(&view, 3, "3\u{a0}on-demand pools not listening");
    assert_one_phrase(
        &none_listening(&["a", "b", "c", "d"]),
        "4 on-demand pools not listening",
    );
}

#[test]
fn the_clause_alone_is_measured_against_127_units() {
    // "Marshal: " and " not listening" take 23 units, with no count in front
    let at_the_limit = "a".repeat(104);
    let view = none_listening(&[&at_the_limit]);
    assert_eq!(units(&view), TOOLTIP_UNITS);
    assert_named_phrase(&view, &format!("{at_the_limit} not listening"));
    let view = none_listening(&[&"a".repeat(105)]);
    assert_one_phrase(&view, "1 on-demand pool not listening");
    assert_eq!(
        line_of(&view),
        "Running since today 03:15 · 1\u{a0}pool · 1\u{a0}on-demand pool not listening"
    );

    let (first, at_the_limit) = ("a".repeat(64), "b".repeat(35));
    let view = none_listening(&[&first, &at_the_limit]);
    assert_eq!(units(&view), TOOLTIP_UNITS);
    assert_named_phrase(&view, &format!("{first} and {at_the_limit} not listening"));
    let view = none_listening(&[&first, &"b".repeat(36)]);
    assert_one_phrase(&view, "2 on-demand pools not listening");

    // a character outside the Basic Multilingual Plane is two units
    let fits = format!("{}😀", "a".repeat(102));
    let view = none_listening(&[&fits]);
    assert_eq!(units(&view), TOOLTIP_UNITS);
    assert_named_phrase(&view, &format!("{fits} not listening"));
    let over = format!("{}😀", "a".repeat(103));
    assert_one_phrase(&none_listening(&[&over]), "1 on-demand pool not listening");
}

#[test]
fn the_line_decides_between_naming_and_counting_by_the_listeners_as_they_are_now() {
    // two names that fit, then a third pool falls: the line counts at once, and the phrase
    // follows once the fall settles
    let (first, second) = ("a".repeat(64), "b".repeat(35));
    let listening = on_demand_host(
        "running",
        &[
            (&first, "stopped"),
            (&second, "stopped"),
            ("ci-small", "listening"),
        ],
    );
    let fallen = listener_in(&listening, "ci-small", "stopped");
    let mut tracker = Tracker::new();
    let first_look = step(&mut tracker, &listening, 0);
    assert_named_phrase(
        &first_look.view,
        &format!("{first} and {second} not listening"),
    );
    assert_line(
        &first_look.view,
        3,
        &format!("{first} and {second} not listening"),
    );
    let held = step(&mut tracker, &fallen, 10);
    assert_named_phrase(&held.view, &format!("{first} and {second} not listening"));
    assert_line(&held.view, 3, "3\u{a0}on-demand pools not listening");
}

#[test]
fn every_listener_state_but_listening_and_a_skipped_pool_do_not_listen() {
    for state in [
        "another_listener",
        "rejected",
        "store_error",
        "backing_off",
        "stopped",
        "a_state_this_version_does_not_know",
    ] {
        let view = view_of(&on_demand_host(
            "running",
            &[("ci-large", state), ("ci-small", "listening")],
        ));
        assert_named_phrase(&view, "ci-large not listening");
        assert_eq!(view.icon, IconState::SomeNotUp, "{state}");
    }
    let mut skipped = pool("ci-large", "listening");
    skipped["state"] = json!("skipped");
    let snapshot = patched("running", |value| {
        value["pools"] = json!([skipped, pool("ci-small", "listening")]);
    });
    let view = view_of(&snapshot);
    assert_eq!(view.summary.heading, "1 of 2 on-demand pools listening");
    assert_named_phrase(&view, "ci-large not listening");
    assert_eq!(
        line_of(&view),
        "Running since today 03:15 · 2\u{a0}pools, 1\u{a0}skipped · ci-large not listening"
    );
}

#[test]
fn the_heading_counts_the_listeners_in_every_state_but_a_healthy_running_one() {
    let heading = |fixture: &str| {
        view_of(&on_demand_host(fixture, &LARGE_DOWN))
            .summary
            .heading
    };
    for fixture in [
        "running",
        "resuming",
        "stopping",
        "quitting",
        "building",
        "stopped_by_you",
        "stopped_restart_limit",
        "unknown_agent_state",
    ] {
        assert_eq!(
            heading(fixture),
            "1 of 2 on-demand pools listening",
            "{fixture}"
        );
    }
    // a state outside the agent's control that still has a snapshot
    let lost = Connection::LostContact {
        last_heard_ms: at(3, 50, 0),
        cause: Cause::Dropped,
    };
    let view = view_in(lost, Some(&on_demand_host("running", &BOTH_LISTEN)));
    assert_eq!(view.summary.heading, "2 of 2 on-demand pools listening");
    // every listener listening reads the heading's healthy form only while running
    for fixture in ["resuming", "stopping", "stopped_by_you"] {
        let view = view_of(&on_demand_host(fixture, &BOTH_LISTEN));
        assert_eq!(
            view.summary.heading, "2 of 2 on-demand pools listening",
            "{fixture}"
        );
    }
    let running = view_of(&on_demand_host("running", &BOTH_LISTEN));
    assert_eq!(running.summary.heading, "All on-demand pools listening");
}

#[test]
fn a_running_state_that_is_not_plain_keeps_its_phrase_and_the_healthy_heading() {
    let drain = |listeners: &[(&str, &str)]| {
        on_demand_host_with("running", listeners, |value| {
            value["agent"]["update"] = json!({
                "version": "1.4.0", "waiting": 2, "deadline": at(9, 15, 0), "pid": 4242
            });
        })
    };
    // a drain comes before the listener clause, in the phrase and in the line, and keeps
    // the glyph of the listeners
    let healthy = view_of(&drain(&BOTH_LISTEN));
    assert_eq!(healthy.summary.heading, "All on-demand pools listening");
    assert_one_phrase(
        &healthy,
        "updating to 1.4.0: waiting for 2 runners to finish",
    );
    assert_eq!(healthy.icon, IconState::AllUp);
    let down = view_of(&drain(&LARGE_DOWN));
    assert_eq!(down.summary.heading, "1 of 2 on-demand pools listening");
    assert_one_phrase(&down, "updating to 1.4.0: waiting for 2 runners to finish");
    assert_eq!(
        line_of(&down),
        "Updating to 1.4.0: waiting for 2\u{a0}runners to finish"
    );
    assert_eq!(down.icon, IconState::SomeNotUp);

    // a restart after a failure is some not up, whatever the listeners. the agent lists no
    // pools while a restart is due, so these snapshots pin the rule, not a state it sends
    let restarting = patched("running", |value| {
        value["pools"] = json!([pool("ci-large", "stopped"), pool("ci-small", "listening")]);
        value["agent"]["restart_due"] = json!(at(3, 52, 0));
    });
    let view = view_of(&restarting);
    assert_eq!(view.summary.heading, "1 of 2 on-demand pools listening");
    assert_one_phrase(&view, "restarting after a failure");
    assert!(!line_of(&view).contains("not listening"));
    let restarting = patched("running", |value| {
        value["pools"] = json!([pool("ci-large", "listening")]);
        value["agent"]["restart_due"] = json!(at(3, 52, 0));
    });
    let view = view_of(&restarting);
    assert_eq!(view.summary.heading, "All on-demand pools listening");
    assert_eq!(view.icon, IconState::SomeNotUp);

    // every pool waiting for the engine
    let waiting = patched("waiting_for_docker", |value| {
        value["pools"] = json!([pool("ci-large", "stopped"), pool("ci-small", "stopped")]);
        for pool in value["pools"].as_array_mut().unwrap() {
            pool["state"] = json!("waiting_for_docker");
        }
    });
    let view = view_of(&waiting);
    assert_eq!(view.summary.heading, "0 of 2 on-demand pools listening");
    assert_one_phrase(&view, "waiting for Docker");
    assert!(!line_of(&view).contains("not listening"));
}

#[test]
fn quitting_building_and_a_stop_keep_their_phrases_on_a_host_with_only_on_demand_pools() {
    let view = view_of(&on_demand_host("quitting", &LARGE_DOWN));
    assert_one_phrase(&view, "quitting");
    for fixture in [
        "building",
        "stopped_by_you",
        "stopped_restart_limit",
        "stopped_no_pool_started",
        "stopped_image_missing",
        "newer_agent_stopped",
    ] {
        let view = view_of(&on_demand_host(fixture, &LARGE_DOWN));
        assert_eq!(view.tooltip, view_of(&load(fixture)).tooltip, "{fixture}");
        assert!(!view.tooltip.contains("listening"), "{}", view.tooltip);
    }
}

#[test]
fn one_phrase_serves_every_state_of_a_host_with_only_on_demand_pools() {
    for fixture in [
        "running",
        "resuming",
        "stopping",
        "quitting",
        "building",
        "stopped_by_you",
        "stopped_restart_limit",
    ] {
        for listeners in [BOTH_LISTEN, LARGE_DOWN, BOTH_DOWN] {
            let view = view_of(&on_demand_host(fixture, &listeners));
            let phrase = view
                .tooltip
                .strip_prefix("Marshal: ")
                .unwrap_or_else(|| panic!("{}", view.tooltip));
            // the menu and the announcement say the phrase with a capital, unless it starts
            // with a pool's name
            let named = phrase.starts_with("ci-");
            let said = if named {
                phrase.to_string()
            } else {
                format!("{}{}", phrase[..1].to_uppercase(), &phrase[1..])
            };
            assert_eq!(view.menu.summary, said, "{fixture}");
            assert_eq!(view.summary.menu_line, said, "{fixture}");
            assert_eq!(view.summary.spoken, said, "{fixture}");
        }
    }
}

#[test]
fn a_listener_that_stops_listening_on_a_host_with_only_on_demand_pools_settles_over_30_s() {
    let listening = on_demand_host("running", &BOTH_LISTEN);
    let fallen = listener_in(&listening, "ci-large", "backing_off");
    let mut tracker = Tracker::new();
    let first = step(&mut tracker, &listening, 0);
    assert_one_phrase(&first.view, "all on-demand pools listening");
    assert_eq!(first.view.icon, IconState::AllUp);

    // the window follows at once; the icon, tooltip, menu and announcement hold
    let held = step(&mut tracker, &fallen, 10);
    assert_eq!(
        held.view.summary.heading,
        "1 of 2 on-demand pools listening"
    );
    assert_line(&held.view, 2, "ci-large not listening");
    assert_one_phrase(&held.view, "all on-demand pools listening");
    assert_eq!(held.view.icon, IconState::AllUp);
    assert_eq!(
        held.announced.recheck_at_ms,
        Some(at(3, 52, 0) + 40 * SECOND)
    );
    let before = step(&mut tracker, &fallen, 40 - 1);
    assert_one_phrase(&before.view, "all on-demand pools listening");
    assert_eq!(before.view.icon, IconState::AllUp);

    let settled = step(&mut tracker, &fallen, 40);
    assert_named_phrase(&settled.view, "ci-large not listening");
    assert_eq!(settled.view.icon, IconState::SomeNotUp);
    assert_eq!(settled.announced.recheck_at_ms, None);
    assert!(
        settled
            .announced
            .messages
            .contains(&"ci-large not listening".to_string()),
        "{:?}",
        settled.announced.messages
    );

    // listening again counts at once
    let back = step(&mut tracker, &listening, 45);
    assert_eq!(back.view.summary.heading, "All on-demand pools listening");
    assert_one_phrase(&back.view, "all on-demand pools listening");
    assert_eq!(back.view.icon, IconState::AllUp);
    assert_line(&back.view, 2, "");
}

#[test]
fn a_fall_that_ends_within_30_s_never_shows_on_a_host_with_only_on_demand_pools() {
    let listening = on_demand_host("running", &BOTH_LISTEN);
    let fallen = listener_in(&listening, "ci-small", "stopped");
    let mut tracker = Tracker::new();
    step(&mut tracker, &listening, 0);
    step(&mut tracker, &fallen, 10);
    step(&mut tracker, &listening, 20);
    for offset in [30, 45, 120] {
        let update = step(&mut tracker, &listening, offset);
        assert_one_phrase(&update.view, "all on-demand pools listening");
        assert_eq!(update.view.icon, IconState::AllUp);
        assert_eq!(update.announced.recheck_at_ms, None, "{offset} s");
    }
}

#[test]
fn starting_counts_the_settled_listeners_and_stopping_the_live_ones() {
    let listening = on_demand_host("running", &BOTH_LISTEN);
    let starting = on_demand_host("resuming", &LARGE_DOWN);
    let mut tracker = Tracker::new();
    step(&mut tracker, &listening, 0);
    // the listener that fell is still shown as listening on the surfaces that settle
    let held = step(&mut tracker, &starting, 10);
    assert_eq!(
        held.view.summary.heading,
        "1 of 2 on-demand pools listening"
    );
    assert_one_phrase(&held.view, "starting, 2 of 2 on-demand pools listening");
    let settled = step(&mut tracker, &starting, 40);
    assert_one_phrase(&settled.view, "starting, 1 of 2 on-demand pools listening");

    // a stop forgets the history and shows the listeners as they are
    let mut tracker = Tracker::new();
    step(&mut tracker, &listening, 0);
    let stopping = step(&mut tracker, &on_demand_host("stopping", &LARGE_DOWN), 10);
    assert_one_phrase(&stopping.view, "stopping, 1 of 2 on-demand pools listening");
}
