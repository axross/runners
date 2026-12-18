//! the Mac's words: the same snapshots drawn with `MACOS` name Tart, the golden VM,
//! VMs and the login keychain, and nothing of Windows or Docker the view adds itself.

use crate::support::{at, image_item_lines, list, load, load_json, now, patched};
use marshal_cli::agent::snapshot::Snapshot;
use marshal_cli::github_status::GithubStatus;
use marshal_view::{Connection, GithubFeed, Input, MACOS, View, build};
use serde_json::{Value, json};

fn mac_view(name: &str) -> View {
    mac_view_of(&load(name))
}

fn mac_view_of(snapshot: &Snapshot) -> View {
    build(&Input::new(Connection::Connected, Some(snapshot), now()).words(MACOS))
}

/// a running Mac with M3's items, in the codes and fields the agent sends, as a fake
/// snapshot: a slot waiting for the macOS VM limit and one for a VM's deletion,
/// the golden macOS VM after the Linux one with a base-age warning, and leftover VMs
/// of a configured pool and of one no longer configured.
fn with_m3_items() -> Snapshot {
    with_golden_macos_vm("2.338.2", json!([{"code": "base_old", "days": 45}]))
}

/// [`with_m3_items`] with the golden macOS VM built with runner `runner_version`
/// and carrying `warnings`, which are the ones the agent can send together: at most
/// one of the runner's age warnings, and `runner_age_unknown` only without the others.
/// A runner age warning's code, days and version are kept in step by hand with the
/// CLI's `the_golden_macos_vm_entry_warns_of_its_runner_in_the_linux_golden_vms_age_bands`.
fn with_golden_macos_vm(runner_version: &str, warnings: Value) -> Snapshot {
    patched("running", |value| {
        let runners = &mut value["pools"][1]["runners"];
        runners[0]["state"] = json!("waiting_for_vm_limit");
        runners[0]["workload"] = Value::Null;
        runners[0]["workload_kind"] = json!("vm");
        runners[0]["reason"] = json!("two macOS VMs exist, the most macOS allows");
        runners[1]["state"] = json!("waiting_for_vm_deletion");
        runners[1]["workload"] = json!("marshal-mac-2-20261104030000000");
        runners[1]["workload_kind"] = json!("vm");
        // the image `dump_view` adds, with this runner's version and these warnings
        let mut image = load_json("images/golden_macos_vm");
        set_image_line(
            &mut image,
            "name",
            &format!("marshal-golden-macos-g1-r{runner_version}-20261101000000"),
        );
        set_image_line(&mut image, "runner-version", runner_version);
        image["warnings"] = warnings;
        value["images"].as_array_mut().unwrap().push(image);
        value["leftovers"] = json!([
            {"kind": "container", "name": "app-1-20261104020000000"},
            {"kind": "vm_unconfigured_pool", "name": "old-1-20261103020000000"}
        ]);
    })
}

/// sets the value of the image's line called `name`, which the fixture has to hold.
fn set_image_line(image: &mut Value, name: &str, value: &str) {
    let line = image["lines"]
        .as_array_mut()
        .and_then(|lines| lines.iter_mut().find(|line| line["name"] == name))
        .unwrap_or_else(|| panic!("the image has no {name} line"));
    line["value"] = json!(value);
}

/// every line of the Mac's image items, one to a line.
fn image_item_lines_of(snapshot: &Snapshot) -> String {
    image_lines_of(&mac_view_of(snapshot))
}

fn image_lines_of(view: &View) -> String {
    image_item_lines(view)
        .into_iter()
        .flat_map(|(_, lines)| lines)
        .collect::<Vec<_>>()
        .join("\n")
}

fn strings(value: &Value, out: &mut Vec<String>) {
    match value {
        Value::String(text) => out.push(text.clone()),
        Value::Array(items) => items.iter().for_each(|item| strings(item, out)),
        Value::Object(map) => map.values().for_each(|item| strings(item, out)),
        _ => {}
    }
}

/// every text of the view, as the window receives it.
fn texts(view: &View) -> Vec<String> {
    let mut out = Vec::new();
    strings(
        &serde_json::to_value(view).expect("a view serializes"),
        &mut out,
    );
    out
}

fn joined(view: &View) -> String {
    texts(view).join("\n")
}

#[test]
fn the_macs_view_adds_no_windows_or_docker_words() {
    for name in [
        "waiting_for_docker",
        "building",
        "build_failed",
        "build_ready",
        "stopped_image_missing",
        "image_out_of_date",
        "leftover",
        "diagnostics",
        "token_rejected",
        "running",
        "on_demand",
        "on_demand_mac",
    ] {
        let fixture = {
            let mut out = Vec::new();
            strings(&load_json(name), &mut out);
            out
        };
        for text in texts(&mac_view(name)) {
            // the agent's own texts in the fixture are the Windows agent's; on the Mac
            // the agent words them itself.
            // the view starts a reason with a capital, which the fixture's text does not have
            let uncapitalised: String = text
                .chars()
                .next()
                .into_iter()
                .flat_map(char::to_lowercase)
                .chain(text.chars().skip(1))
                .collect();
            if fixture.iter().any(|from| {
                !from.is_empty()
                    && (text.contains(from.as_str()) || uncapitalised.contains(from.as_str()))
            }) {
                continue;
            }
            let lower = text.to_lowercase();
            for windows in [
                "windows",
                "docker",
                "container",
                "credential manager",
                "task manager",
                ".exe",
                "runner image",
                "%localappdata%",
            ] {
                assert!(
                    !lower.contains(windows),
                    "{name}: {text:?} names {windows:?}"
                );
            }
        }
    }
}

/// the context line and the phrase name the Mac's own words where they differ from
/// Windows': the golden VM, and Tart in place of Docker.
#[test]
fn the_macs_context_line_names_the_golden_vm_and_tart() {
    for (fixture, line, phrase) in [
        (
            "stopped_image_missing",
            "Stopped since today 03:41 · the golden VM cannot run jobs",
            "Marshal: stopped, the golden VM cannot run jobs",
        ),
        (
            "build_failed",
            "Stopped since today 03:45 · the golden VM build failed",
            "Marshal: stopped, the golden VM build failed",
        ),
        (
            "waiting_for_docker",
            "Waiting for Tart · running since today 03:15 · 3\u{a0}pools",
            "Marshal: waiting for Tart",
        ),
        (
            "restarting",
            "Restarting after a failure at 03:52 · running since today 03:15",
            "Marshal: restarting after a failure",
        ),
    ] {
        let view = mac_view(fixture);
        assert_eq!(view.summary.line, line, "{fixture}");
        assert_eq!(view.tooltip, phrase, "{fixture}");
        let spoken = phrase.trim_start_matches("Marshal: ");
        assert_eq!(
            view.menu.summary,
            format!("{}{}", spoken[..1].to_uppercase(), &spoken[1..]),
            "{fixture}"
        );
    }
}

/// a reason the Mac's agent words starts a message line with a capital.
#[test]
fn a_reason_the_macs_agent_wrote_starts_with_a_capital() {
    let snapshot = patched("stopped_image_missing", |value| {
        value["agent"]["reason"]["message"] = "the golden VM is missing".into();
    });
    let view = mac_view_of(&snapshot);
    let banner = view.banners().first().copied().expect("a banner");
    assert_eq!(banner.lines[0], "The golden VM is missing");
    assert_eq!(
        banner.announcement,
        "Stopped: the golden VM cannot run jobs. The golden VM is missing"
    );
}

/// the view draws an on-demand line for any snapshot that carries `on_demand`, on either host.
/// the existing Mac fixtures carry none, because they hold no pool with `scale_set`, so this
/// checks that they draw none.
#[test]
fn mac_snapshots_without_on_demand_data_draw_no_on_demand_line() {
    let mut views: Vec<(String, View)> = [
        "waiting_for_docker",
        "building",
        "leftover",
        "diagnostics",
        "token_rejected",
        "running",
    ]
    .into_iter()
    .map(|name| (name.to_string(), mac_view(name)))
    .collect();
    views.push(("with_m3_items".to_string(), mac_view_of(&with_m3_items())));
    for (name, view) in &views {
        assert!(
            view.list()
                .is_none_or(|window| window.pools.iter().all(|card| card.on_demand.is_none())),
            "{name} has an on-demand line"
        );
        assert!(
            !joined(view).to_lowercase().contains("on demand"),
            "{name}: {}",
            joined(view)
        );
    }
    assert!(
        views.iter().any(|(_, view)| view.list().is_some()),
        "no fixture drew a pool card"
    );
}

fn mac_on_demand_status() -> GithubStatus {
    serde_json::from_value(load_json("github/on_demand_mac")).expect("a scale-set status")
}

fn mac_on_demand_view(snapshot: &Snapshot, status: &GithubStatus) -> View {
    let feed = GithubFeed::Live {
        opened_ms: at(3, 50, 0),
        status: Some(status),
    };
    build(
        &Input::new(Connection::Connected, Some(snapshot), now())
            .words(MACOS)
            .github(feed),
    )
}

#[test]
fn a_mac_linux_pool_draws_its_on_demand_line_with_the_assigned_count_beside_the_vm_pool() {
    let snapshot = load("on_demand_mac");
    let view = mac_on_demand_view(&snapshot, &mac_on_demand_status());
    let cards = &list(&view).pools;
    let lines: Vec<Option<&str>> = cards
        .iter()
        .map(|card| {
            card.on_demand
                .as_ref()
                .map(|listener| listener.line.as_str())
        })
        .collect();
    assert_eq!(
        lines,
        [
            Some("On demand · axmc-linux · Listening · 2 assigned"),
            Some("On demand · axmc-idle · Listening · 0 assigned"),
            None,
        ]
    );
    // the always-on macOS pool keeps its VM states and gains nothing
    let native = &cards[2];
    assert!(native.on_demand.is_none());
    assert!(
        texts(&view)
            .iter()
            .any(|text| text.contains("two macOS VMs exist")),
        "{}",
        joined(&view)
    );
    let without = patched("on_demand_mac", |value| {
        for pool in value["pools"].as_array_mut().unwrap() {
            pool.as_object_mut().unwrap().remove("on_demand");
        }
    });
    let baseline = mac_on_demand_view(&without, &mac_on_demand_status());
    assert_eq!(cards[2], list(&baseline).pools[2]);
    assert_eq!(list(&view).header.controls, list(&baseline).header.controls);
    // only the count differs: the on-demand pools leave it
    assert_eq!(view.menu.items, baseline.menu.items);
    assert_eq!(view.menu.summary, "1 of 2 runners up");
    assert_eq!(baseline.menu.summary, "2 of 5 runners up");
}

#[test]
fn the_assigned_count_waits_for_the_github_subscription_on_the_mac_too() {
    let snapshot = load("on_demand_mac");
    let view = build(
        &Input::new(Connection::Connected, Some(&snapshot), now())
            .words(MACOS)
            .github(GithubFeed::Off),
    );
    let lines: Vec<&str> = list(&view)
        .pools
        .iter()
        .filter_map(|card| card.on_demand.as_ref())
        .map(|listener| listener.line.as_str())
        .collect();
    assert_eq!(
        lines,
        [
            "On demand · axmc-linux · Listening",
            "On demand · axmc-idle · Listening"
        ]
    );
}

#[test]
fn every_listener_state_draws_on_the_mac_without_windows_or_docker_words() {
    let states = [
        ("listening", "Listening"),
        ("another_listener", "Another listener"),
        ("rejected", "Rejected"),
        ("store_error", "Token store error"),
        ("backing_off", "Backing off"),
        ("stopped", "Stopped"),
    ];
    for (state, words) in states {
        let snapshot = patched("on_demand_mac", |value| {
            let listener = &mut value["pools"][0]["on_demand"];
            listener["state"] = json!(state);
            match state {
                "rejected" => listener["reason"] = json!("scale-set label mismatch"),
                "store_error" => {
                    listener["store_error_kind"] = json!("needs_user");
                    listener["store_error_code"] = json!(-25308);
                }
                "backing_off" => listener["reason"] = json!("service could not be reached"),
                _ => {}
            }
        });
        let view = mac_on_demand_view(&snapshot, &mac_on_demand_status());
        let listener = list(&view).pools[0].on_demand.clone().unwrap();
        assert!(
            listener
                .line
                .starts_with(&format!("On demand · axmc-linux · {words}")),
            "{state}: {}",
            listener.line
        );
        if state == "store_error" {
            assert_eq!(
                listener.detail.as_deref(),
                Some("Token store: needs_user · code -25308")
            );
        }
        let attention = listener
            .attention
            .as_ref()
            .expect("a listener change is announced");
        assert!(
            attention
                .text
                .starts_with(&format!("Pool vm: On demand · axmc-linux · {words}")),
            "{state}: {}",
            attention.text
        );
        let all = joined(&view).to_lowercase();
        for windows in ["windows", "docker", "credential manager", "task manager"] {
            assert!(
                !all.contains(windows),
                "{state}: the view names {windows:?}: {all}"
            );
        }
    }
}

#[test]
fn waiting_names_tart_and_how_to_install_it() {
    let all = joined(&mac_view("waiting_for_docker"));
    assert!(all.contains("Waiting for Tart"), "{all}");
    assert!(all.contains("Install Tart and Softnet"), "{all}");
}

#[test]
fn build_names_the_golden_vm() {
    for name in ["building", "build_failed", "stopped_image_missing"] {
        let all = joined(&mac_view(name));
        assert!(all.contains("golden VM"), "{name}: {all}");
    }
}

#[test]
fn leftovers_are_vms() {
    let all = joined(&mac_view("leftover"));
    assert!(all.contains("VM"), "{all}");
}

#[test]
fn tokens_are_kept_in_the_login_keychain() {
    let all = joined(&mac_view("token_rejected"));
    assert!(all.contains("login keychain"), "{all}");
}

#[test]
fn m3s_slots_say_what_they_wait_for() {
    let view = mac_view_of(&with_m3_items());
    let rows = &list(&view).pools[1].runners;
    assert_eq!(rows[0].state, "Waiting for the macOS VM limit");
    assert_eq!(
        rows[0].detail.as_deref(),
        Some("two macOS VMs exist, the most macOS allows")
    );
    assert_eq!(
        rows[1].state,
        "Waiting for the deletion of VM marshal-mac-2-20261104030000000"
    );
    assert_eq!(list(&view).pools[0].runners[0].state, "VM running");
}

#[test]
fn the_golden_macos_vm_follows_the_linux_one_with_its_own_warnings() {
    let view = mac_view_of(&with_m3_items());
    let card = &list(&view).image_card;
    assert_eq!(card.images[1].label, "Golden macOS VM");
    let rows: Vec<_> = card.images[1]
        .rows
        .iter()
        .map(|row| (row.term, row.value.as_str()))
        .collect();
    assert_eq!(
        rows,
        [
            ("VM", "marshal-golden-macos-g1-r2.338.2-20261101000000"),
            ("Built", "unknown"),
            ("Version", "1"),
            ("Runner", "2.338.2"),
            ("macOS base", "published 2026-09-20"),
        ]
    );
    let warnings = image_lines_of(&view);
    assert!(
        warnings.contains("The golden macOS VM's macOS base was published 45 days ago; update Marshal to get a newer base, then build the golden macOS VM again."),
        "{warnings}"
    );
    // the Linux golden VM's warning keeps naming the golden VM
    assert!(warnings.contains("a newer runner may exist"), "{warnings}");
}

#[test]
fn a_golden_macos_vm_runner_of_unknown_age_says_so() {
    let warnings = image_item_lines_of(&with_golden_macos_vm(
        "2.338.2",
        json!([{"code": "runner_age_unknown"}, {"code": "base_old", "days": 45}]),
    ));
    assert!(
        warnings.contains(
            "The golden macOS VM's runner has no known release date, so its age is unknown."
        ),
        "{warnings}"
    );
}

#[test]
fn a_golden_macos_vm_runner_released_10_days_ago_may_have_a_newer_one() {
    let warnings = image_item_lines_of(&with_golden_macos_vm(
        "2.337.0",
        json!([{"code": "runner_may_be_newer", "days": 10, "version": "2.337.0"}]),
    ));
    let line = "Runner 2.337.0 was released 10 days ago, and a newer runner may exist.";
    assert_eq!(warnings.matches(line).count(), 1, "{warnings}");
    // beside the Linux golden VM's own may-be-newer warning, for another runner
    assert!(
        warnings.contains("Runner 2.338.2 was released 9 days ago, and a newer runner may exist."),
        "{warnings}"
    );
    assert!(!warnings.contains("never updates itself"), "{warnings}");
}

#[test]
fn a_golden_macos_vm_runner_released_21_days_ago_never_updates_itself() {
    let warnings = image_item_lines_of(&with_golden_macos_vm(
        "2.337.0",
        json!([{"code": "runner_old", "days": 21, "version": "2.337.0"}]),
    ));
    assert!(
        warnings.contains("Runner 2.337.0 was released 21 days ago and never updates itself; update Marshal to get a newer runner, then build the golden macOS VM again before GitHub stops sending jobs to it."),
        "{warnings}"
    );
}

#[test]
fn a_vm_of_a_pool_no_longer_configured_is_not_promised_to_the_next_start() {
    let view = mac_view_of(&with_m3_items());
    let all = joined(&view);
    assert!(
        all.contains("app-1-20261104020000000 remains; the next start removes it."),
        "{all}"
    );
    assert!(
        all.contains("old-1-20261103020000000 is from a pool no longer configured, so Marshal does not delete it; macOS Runner Host says how to delete it."),
        "{all}"
    );
    assert!(
        !all.contains("tart delete"),
        "no command in the window: {all}"
    );

    let only_unconfigured = patched("running", |value| {
        value["leftovers"] = json!([
            {"kind": "vm_unconfigured_pool", "name": "old-1-20261103020000000"}
        ]);
    });
    let all = joined(&mac_view_of(&only_unconfigured));
    assert!(
        all.contains("A VM of a pool no longer configured remains"),
        "{all}"
    );
    assert!(!all.contains("the next start removes"), "{all}");
}

#[test]
fn the_next_launch_says_the_last_agent_ended_because_marshal_moved() {
    let snapshot = load("running");
    let after = build(
        &Input::new(Connection::Connected, Some(&snapshot), now())
            .words(MACOS)
            .after_moved(true),
    );
    assert!(
        joined(&after).contains("The last agent ended because Marshal was moved"),
        "{}",
        joined(&after)
    );
    assert!(!joined(&mac_view("running")).contains("because Marshal was moved"));
}

#[test]
fn the_macs_menu_is_in_title_case() {
    let labels: Vec<String> = mac_view("running")
        .menu
        .items
        .iter()
        .map(|item| item.label.clone())
        .collect();
    assert_eq!(
        labels,
        [
            "Open Marshal",
            "Start All Runners",
            "Stop All Runners",
            "Build Image",
            "Quit Marshal"
        ]
    );
}
