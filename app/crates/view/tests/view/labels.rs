//! the labels a pool card carries: the reported ones in the agent's order, a marker for a
//! snapshot that has none for the pool, nothing for an on-demand pool without any, and the
//! line of words the page draws from them.

use marshal_view::{Cause, Connection, PoolCard, PoolLabels};
use serde_json::json;

use crate::support::*;

fn cards(snapshot: &marshal_cli::agent::snapshot::Snapshot) -> Vec<PoolCard> {
    list(&view_of(snapshot)).pools.clone()
}

fn reported(labels: &[&str]) -> Option<PoolLabels> {
    Some(PoolLabels::Reported(
        labels.iter().map(ToString::to_string).collect(),
    ))
}

#[test]
fn an_always_on_pool_carries_the_reported_labels_in_the_agents_order() {
    let snapshot = patched("running", |value| {
        value["pools"][0]["labels"] = json!(["self-hosted", "linux", "x64", "axpc"]);
        value["pools"][1]["labels"] = json!(["self-hosted", "linux", "x64", "big", "alpha"]);
    });
    let cards = cards(&snapshot);
    assert_eq!(
        cards[0].labels,
        reported(&["self-hosted", "linux", "x64", "axpc"])
    );
    assert_eq!(
        cards[1].labels,
        reported(&["self-hosted", "linux", "x64", "big", "alpha"])
    );
}

#[test]
fn a_pool_stopped_or_skipped_still_carries_the_labels_it_reports() {
    for fixture in ["stopped_no_pool_started", "waiting_for_docker", "held"] {
        let snapshot = patched(fixture, |value| {
            for pool in value["pools"].as_array_mut().unwrap() {
                pool["labels"] = json!(["self-hosted", "linux", "x64", "axpc"]);
            }
        });
        let cards = cards(&snapshot);
        assert!(!cards.is_empty(), "{fixture}");
        for card in cards {
            assert_eq!(
                card.labels,
                reported(&["self-hosted", "linux", "x64", "axpc"]),
                "{fixture}: {}",
                card.state
            );
        }
    }
}

#[test]
fn a_snapshot_without_labels_reads_as_from_an_agent_that_does_not_report_them() {
    for fixture in [
        "running",
        "stopped_no_pool_started",
        "all_up",
        "on_demand_mac",
    ] {
        for card in cards(&load(fixture)) {
            let expected = card.on_demand.is_none().then_some(PoolLabels::NotReported);
            assert_eq!(card.labels, expected, "{fixture}: {}", card.name);
        }
    }
    // an empty list is a report: the agent said the pool has none
    let empty = patched("running", |value| value["pools"][0]["labels"] = json!([]));
    assert_eq!(cards(&empty)[0].labels, reported(&[]));
}

#[test]
fn an_on_demand_pool_without_labels_carries_none() {
    let cards = cards(&load("on_demand_mac"));
    assert_eq!(cards[0].labels, None, "{}", cards[0].name);
    assert_eq!(cards[1].labels, None, "{}", cards[1].name);
    assert_eq!(
        cards[2].labels,
        Some(PoolLabels::NotReported),
        "the always-on pool beside them"
    );
}

#[test]
fn an_always_on_pool_that_still_carries_its_old_listeners_block_keeps_its_reported_labels() {
    let snapshot = patched("on_demand_mac", |value| {
        for pool in value["pools"].as_array_mut().unwrap() {
            pool["labels"] = json!(["self-hosted", "macOS", "ARM64"]);
        }
    });
    for card in cards(&snapshot) {
        assert_eq!(
            card.labels,
            reported(&["self-hosted", "macOS", "ARM64"]),
            "{}",
            card.name
        );
    }
}

#[test]
fn a_label_is_cleaned_as_the_agents_other_text_is() {
    let token = format!("ghp_{}", "Q".repeat(36));
    let labelled = patched("running", |value| {
        value["pools"][0]["labels"] = json!(["self-hosted", token]);
    });
    assert_eq!(
        cards(&labelled)[0].labels,
        reported(&["self-hosted", "<token>"])
    );
}

#[test]
fn the_labels_change_nothing_of_the_window_but_the_cards_line() {
    let labelled = patched("running", |value| {
        value["pools"][0]["labels"] = json!(["self-hosted", "linux", "x64", "axpc"]);
    });
    let mut with = serde_json::to_value(view_of(&labelled)).unwrap();
    let mut without = serde_json::to_value(view_of(&load("running"))).unwrap();
    for view in [&mut with, &mut without] {
        for card in view["window"]["body"]["pools"].as_array_mut().unwrap() {
            card.as_object_mut().unwrap().remove("labels");
        }
    }
    assert_eq!(with, without);
}

/// the card's `labels` as the page receives it.
fn line_of(snapshot: &marshal_cli::agent::snapshot::Snapshot, pool: usize) -> serde_json::Value {
    serde_json::to_value(view_of(snapshot)).unwrap()["window"]["body"]["pools"][pool]["labels"]
        .clone()
}

#[test]
fn the_page_receives_the_line_with_each_label_and_its_comma_kept_whole() {
    let snapshot = patched("running", |value| {
        value["pools"][0]["labels"] = json!(["self-hosted", "linux", "x64", "axpc"]);
        value["pools"][1]["labels"] = json!(["self-hosted"]);
    });
    assert_eq!(
        line_of(&snapshot, 0),
        json!({ "lead": "Labels: ", "items": ["self-hosted,", "linux,", "x64,", "axpc"] })
    );
    assert_eq!(
        line_of(&snapshot, 1),
        json!({ "lead": "Labels: ", "items": ["self-hosted"] })
    );
}

#[test]
fn an_agent_that_does_not_report_them_gets_the_sentence_and_no_items() {
    assert_eq!(
        line_of(&load("running"), 0),
        json!({
            "lead": "Labels unavailable: the running agent does not report them.",
            "items": []
        })
    );
}

#[test]
fn a_pool_that_reports_an_empty_list_says_none() {
    let empty = patched("running", |value| value["pools"][0]["labels"] = json!([]));
    assert_eq!(
        line_of(&empty, 0),
        json!({ "lead": "Labels: ", "items": ["none"] })
    );
}

#[test]
fn an_on_demand_card_carries_no_line() {
    assert_eq!(line_of(&load("on_demand_mac"), 0), serde_json::Value::Null);
}

#[test]
fn under_lost_contact_the_cards_keep_the_labels_of_the_last_list_heard() {
    let snapshot = patched("running", |value| {
        value["pools"][0]["labels"] = json!(["self-hosted", "linux", "x64", "axpc"]);
    });
    let view = view_in(
        Connection::LostContact {
            last_heard_ms: at(3, 50, 0),
            cause: Cause::Dropped,
        },
        Some(&snapshot),
    );
    let cards = &list(&view).pools;
    assert_eq!(
        cards[0].labels,
        reported(&["self-hosted", "linux", "x64", "axpc"])
    );
    assert!(cards[0].from.is_some(), "the card says it is the last list");
    assert_eq!(cards[1].labels, Some(PoolLabels::NotReported));
}
