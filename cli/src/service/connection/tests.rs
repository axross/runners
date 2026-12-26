//! the protocol as a connection serves it, against a client at the other end of a
//! stream, with the runtime's clock paused: each limit is reached by moving the
//! clock or by a message of the size in question.

use std::pin::Pin;
use std::sync::{Mutex, MutexGuard};
use std::task::{Context, Poll, Waker};

use serde_json::{Value, json};
use tokio::io::{AsyncWriteExt, DuplexStream, WriteHalf};
use tokio::time::{Instant, advance, sleep};

use crewshed_client::catalogue::describe;
use crewshed_client::loss::Loss;
use crewshed_client::operation::{CancelledBy, OperationState};
use crewshed_client::params::{RemoveTokenParams, SetTokenParams};

use crate::token_store::{MAX_TOKEN_UTF16_UNITS, accepted_token};
use crate::validate::patterns::{is_owner, is_repository};

use super::super::hub::ToHub;
use super::super::operations::{KEPT_FINISHED, Outcome};
use super::super::testing::{Core, Driven, Peer, RUN_ID, TWO_POOLS, reason, state_of};
use super::*;

fn core() -> Core {
    Core::start(Limits::default())
}

/// lets every task that can go on do so, without moving the clock.
async fn settle() {
    for _ in 0..50 {
        tokio::task::yield_now().await;
    }
}

#[test]
fn the_limits_are_those_of_the_protocol() {
    let limits = Limits::default();
    assert_eq!(limits.handshake, Duration::from_secs(5));
    assert_eq!(limits.silence, Duration::from_secs(90));
    assert_eq!(limits.write, Duration::from_secs(10));
    assert_eq!(limits.coalesce, Duration::from_millis(250));
    assert_eq!(limits.connections, 32);
    assert_eq!(limits.subscriptions, 16);
    assert_eq!(limits.waits, 100);
    assert_eq!(limits.message_in, 4 * 1024 * 1024);
    assert_eq!(limits.message_out, 16 * 1024 * 1024);
}

#[tokio::test(start_paused = true)]
async fn the_handshake_lists_what_is_served_and_no_more() {
    let core = core();
    let mut peer = Peer::connect(&core.shared, 64 * 1024);
    let hello = peer.hello().await;
    let result = &hello["result"];
    assert_eq!(result["version"], 3);
    assert_eq!(result["core_version"], "9.9.9");
    assert_eq!(result["run_id"], RUN_ID);
    assert_eq!(result["topics"], json!(["state"]));
    assert_eq!(
        result["methods"],
        json!([
            "core.hello",
            "core.ping",
            "core.status",
            "core.stop",
            "state.get",
            "state.wait",
            "events.subscribe",
            "events.unsubscribe",
            "operations.list",
            "operations.get",
            "operations.wait",
            "operations.cancel",
        ])
    );
    // each listed method is served, and every other one of the protocol is not
    for method in crewshed_client::catalogue::describe().methods {
        let method = method.name.as_str();
        if METHODS.contains(&method) {
            continue;
        }
        let answer = peer.ask(method, json!({})).await;
        assert_eq!(reason(&answer), "unknown_method", "{method}");
        assert_eq!(answer["error"]["code"], -32601);
        assert_eq!(answer["error"]["data"]["category"], "unsupported");
    }
}

#[tokio::test(start_paused = true)]
async fn a_request_before_the_handshake_is_refused() {
    let core = core();
    let mut peer = Peer::connect(&core.shared, 64 * 1024);
    let early = peer.ask("state.get", json!({})).await;
    assert_eq!(reason(&early), "handshake_required");
    assert!(peer.hello().await["result"].is_object());
    assert!(peer.ask("state.get", json!({})).await["result"].is_object());
}

#[tokio::test(start_paused = true)]
async fn a_client_of_version_2_is_refused_and_disconnected() {
    let core = core();
    let mut peer = Peer::connect(&core.shared, 64 * 1024);
    peer.send_line(r#"{"type":"hello","versions":[2],"client":{"name":"old","version":"1"}}"#)
        .await;
    let refused = peer.read().await;
    assert_eq!(reason(&refused), "invalid_message");
    assert_eq!(refused["id"], Value::Null);
    assert_eq!(peer.next().await, None);
}

#[tokio::test(start_paused = true)]
async fn what_is_no_request_is_refused_and_one_without_an_id_is_not_acted_on() {
    let core = core();
    let mut peer = core.peer().await;
    peer.send_line("{").await;
    let answer = peer.read().await;
    assert_eq!(answer["error"]["code"], -32700);
    assert_eq!(reason(&answer), "invalid_message");
    peer.send_line(r#"[{"jsonrpc":"2.0","id":1,"method":"core.ping"}]"#)
        .await;
    let answer = peer.read().await;
    assert_eq!(answer["error"]["code"], -32600);
    assert_eq!(answer["id"], Value::Null);
    peer.send_line(r#"{"jsonrpc":"2.0","method":"core.stop"}"#)
        .await;
    peer.send_line(r#"{"jsonrpc":"2.0","id":null,"method":"core.stop"}"#)
        .await;
    let answer = peer.read().await;
    assert_eq!(answer["error"]["code"], -32600);
    // the stop without an id did nothing
    let status = peer.ask("core.status", json!({})).await;
    assert_eq!(status["result"]["state_revision"], 1);
    assert!(!core.ended.is_finished());
}

#[tokio::test(start_paused = true)]
async fn unknown_parameters_and_wrong_values_are_refused_without_their_text() {
    let core = core();
    let mut peer = core.peer().await;
    let planted = "ghp_plantedplantedplantedplantedplanted";
    for params in [
        json!({planted: 1}),
        json!({"mode": planted}),
        json!({"wait_limit_seconds": planted}),
        json!({"preview": planted}),
        json!({"request_key": [planted]}),
        json!({"accept": planted}),
    ] {
        let answer = peer.ask("core.stop", params.clone()).await;
        assert_eq!(answer["error"]["code"], -32602, "{params}");
        assert!(!answer.to_string().contains(planted), "{answer}");
    }
    let answer = peer.ask(planted, json!({})).await;
    assert_eq!(reason(&answer), "unknown_method");
    assert!(!answer.to_string().contains(planted), "{answer}");
    assert!(!core.ended.is_finished());
}

#[tokio::test(start_paused = true)]
async fn a_request_key_of_more_than_200_characters_is_refused() {
    let core = core();
    let mut peer = core.peer().await;
    let answer = peer
        .ask(
            "core.stop",
            json!({"preview": true, "request_key": "é".repeat(201)}),
        )
        .await;
    assert_eq!(reason(&answer), "invalid_parameter");
    assert_eq!(answer["error"]["data"]["place"], "params.request_key");
    let answer = peer
        .ask(
            "core.stop",
            json!({"preview": true, "request_key": "é".repeat(200)}),
        )
        .await;
    assert!(answer["result"]["preview"].is_object(), "{answer}");
}

#[tokio::test(start_paused = true)]
async fn the_state_is_read_at_once_or_when_its_revision_is_reached() {
    let driven = Driven::new(Limits::default());
    let mut peer = Peer::connect(&driven.shared, 64 * 1024);
    peer.hello().await;
    let state = peer.ask("state.get", json!({})).await;
    assert_eq!(state["result"]["state_revision"], 1);
    assert_eq!(state["result"]["pools"].as_array().unwrap().len(), 2);
    let reached = peer.ask("state.wait", json!({"state_revision": 1})).await;
    assert_eq!(reached["result"]["state_revision"], 1);

    let waiting = peer.send("state.wait", json!({"state_revision": 3})).await;
    // a later request is answered meanwhile
    peer.ask("core.ping", json!({})).await;
    driven.change(|_| {});
    peer.ask("core.ping", json!({})).await;
    driven.change(|state| state.runners.up = 1);
    let waited = peer.read().await;
    assert_eq!(waited["id"], waiting);
    assert_eq!(waited["result"]["state_revision"], 3);
    assert_eq!(waited["result"]["runners"]["up"], 1);
}

#[tokio::test(start_paused = true)]
async fn a_subscription_begins_with_the_state_and_joins_the_changes_of_250_ms() {
    let driven = Driven::new(Limits::default());
    let mut peer = Peer::connect(&driven.shared, 64 * 1024);
    peer.hello().await;
    let answer = peer
        .ask("events.subscribe", json!({"topic": "state"}))
        .await;
    let subscription = answer["result"]["subscription"].clone();
    let first = peer.read().await;
    assert_eq!(first["method"], "events.update");
    assert_eq!(first["params"]["subscription"], subscription);
    assert_eq!(first["params"]["topic"], "state");
    assert_eq!(first["params"]["state_revision"], 1);
    assert_eq!(first["params"]["snapshot"]["run_id"], RUN_ID);

    let pushed = Instant::now();
    driven.change(|state| state.runners.up = 1);
    settle().await;
    advance(Duration::from_millis(100)).await;
    driven.change(|state| {
        state.pools[0].state = "running".to_string();
        state.pools.pop();
    });
    let update = peer.read().await;
    assert_eq!(pushed.elapsed(), Duration::from_millis(250));
    let params = &update["params"];
    assert_eq!(params["previous_state_revision"], 1);
    assert_eq!(params["state_revision"], 3);
    assert_eq!(params["changed"]["runners"]["up"], 1);
    // only the entry that changed, and the key of the one that is gone
    assert_eq!(params["changed"]["pools"].as_array().unwrap().len(), 1);
    assert_eq!(params["changed"]["pools"][0]["name"], "r");
    assert_eq!(params["removed"]["pools"], json!(["d"]));
    assert!(params["changed"].get("configuration").is_none(), "{update}");

    // after a quiet time a change goes at once
    sleep(Duration::from_secs(1)).await;
    let changed = Instant::now();
    driven.change(|state| state.runners.up = 2);
    let update = peer.read().await;
    assert_eq!(changed.elapsed(), Duration::ZERO);
    assert_eq!(update["params"]["previous_state_revision"], 3);

    peer.ask("events.unsubscribe", json!({"subscription": subscription}))
        .await;
    let again = peer
        .ask("events.unsubscribe", json!({"subscription": subscription}))
        .await;
    assert_eq!(reason(&again), "invalid_parameter");
    assert_eq!(again["error"]["data"]["place"], "params.subscription");
    driven.change(|state| state.runners.up = 3);
    sleep(Duration::from_secs(1)).await;
    assert_eq!(
        peer.ask("core.ping", json!({})).await["result"],
        json!({}),
        "nothing more follows an ended subscription"
    );
}

#[tokio::test(start_paused = true)]
async fn a_client_that_falls_behind_gets_the_whole_state_again() {
    let driven = Driven::new(Limits::default());
    // a stream that holds less than one update
    let mut peer = Peer::connect(&driven.shared, 256);
    peer.hello().await;
    peer.ask("events.subscribe", json!({"topic": "state"}))
        .await;
    peer.read().await;
    // the client stops reading: one update is in the writer's hands, one waits
    // behind it, and the changes after those are never written one by one
    for up in 1..=4 {
        driven.change(|state| state.runners.up = up);
        sleep(Duration::from_millis(300)).await;
    }
    let mut revisions = Vec::new();
    let last = loop {
        let update = peer.read().await;
        revisions.push(update["params"]["state_revision"].as_u64().unwrap());
        if update["params"]["state_revision"] == 5 {
            break update;
        }
    };
    assert_eq!(
        last["params"]["snapshot"]["runners"]["up"], 4,
        "{revisions:?}"
    );
    assert!(last["params"].get("previous_state_revision").is_none());
    assert!(revisions.len() < 4, "{revisions:?}");
}

#[tokio::test(start_paused = true)]
async fn an_event_that_does_not_fit_ends_its_subscription() {
    let driven = Driven::new(Limits {
        message_out: 8 * 1024,
        ..Limits::default()
    });
    let mut peer = Peer::connect(&driven.shared, 64 * 1024);
    peer.hello().await;
    let answer = peer
        .ask("events.subscribe", json!({"topic": "state"}))
        .await;
    let subscription = answer["result"]["subscription"].clone();
    peer.read().await;
    driven.change(|state| state.configuration.path = "x".repeat(8 * 1024));
    let ended = peer.read().await;
    assert_eq!(ended["method"], "events.ended");
    assert_eq!(ended["params"]["subscription"], subscription);
    assert_eq!(ended["params"]["reason"], "too_large");
    assert_eq!(peer.ask("core.ping", json!({})).await["result"], json!({}));
}

#[tokio::test(start_paused = true)]
async fn an_answer_that_does_not_fit_is_an_error_that_says_so() {
    let core = Core::start(Limits {
        message_out: 600,
        ..Limits::default()
    });
    let mut peer = core.peer().await;
    let answer = peer.ask("state.get", json!({})).await;
    assert_eq!(reason(&answer), "answer_too_large");
    assert_eq!(answer["error"]["data"]["category"], "failed");
    assert_eq!(answer["error"]["data"]["retry"], "no");
    assert_eq!(peer.ask("core.ping", json!({})).await["result"], json!({}));
}

#[tokio::test(start_paused = true)]
async fn a_connection_holds_16_subscriptions() {
    let core = core();
    let mut peer = core.peer().await;
    for number in 1..=16 {
        let answer = peer
            .ask("events.subscribe", json!({"topic": "state"}))
            .await;
        assert_eq!(answer["result"]["subscription"], format!("s{number}"));
        assert_eq!(peer.read().await["method"], "events.update");
    }
    let answer = peer
        .ask("events.subscribe", json!({"topic": "state"}))
        .await;
    assert_eq!(reason(&answer), "subscription_limit");
    peer.ask("events.unsubscribe", json!({"subscription": "s1"}))
        .await;
    let answer = peer
        .ask("events.subscribe", json!({"topic": "state"}))
        .await;
    assert_eq!(answer["result"]["subscription"], "s17");
}

#[tokio::test(start_paused = true)]
async fn a_connection_holds_100_requests_that_wait_of_both_methods_together() {
    let driven = Driven::new(Limits::default());
    let mut peer = Peer::connect(&driven.shared, 64 * 1024);
    peer.hello().await;
    for _ in 0..99 {
        peer.send("state.wait", json!({"state_revision": 2})).await;
    }
    peer.send("state.wait", json!({"state_revision": 3})).await;
    let refused = peer.ask("state.wait", json!({"state_revision": 2})).await;
    assert_eq!(reason(&refused), "wait_limit");
    assert_eq!(refused["error"]["code"], -32000);
    // a request that does not wait is answered still, a reached revision included
    peer.ask("state.wait", json!({"state_revision": 1})).await;

    // the 99 are answered, and their places are free again
    driven.change(|_| {});
    for _ in 0..99 {
        assert_eq!(peer.read().await["result"]["state_revision"], 2);
    }
    for _ in 0..99 {
        peer.send("state.wait", json!({"state_revision": 3})).await;
    }
    let refused = peer.ask("state.wait", json!({"state_revision": 3})).await;
    assert_eq!(reason(&refused), "wait_limit");
}

#[tokio::test(start_paused = true)]
async fn the_waits_that_the_hub_holds_count_with_the_others() {
    let mut operation = String::new();
    let core = Core::start_with(Limits::default(), |hub| {
        let origin = ClientInfo {
            kind: "command_line".to_string(),
            name: "test".to_string(),
            version: "1".to_string(),
        };
        operation =
            hub.operations
                .start("runners.stop", origin, None, std::time::SystemTime::now());
    });
    let mut peer = core.peer().await;
    for _ in 0..50 {
        peer.send("operations.wait", json!({"operation": operation}))
            .await;
        peer.send("state.wait", json!({"state_revision": u64::MAX}))
            .await;
    }
    settle().await;
    for (method, params) in [
        ("operations.wait", json!({"operation": operation})),
        ("state.wait", json!({"state_revision": u64::MAX})),
    ] {
        let refused = peer.ask(method, params).await;
        assert_eq!(reason(&refused), "wait_limit", "{method}");
    }
    // another connection has places of its own
    let mut other = core.peer().await;
    other
        .send("operations.wait", json!({"operation": operation}))
        .await;
    other.ask("core.ping", json!({})).await;

    // the held ones go on: the end of the core answers those of the operation
    let stop = peer.send("core.stop", json!({"mode": "now"})).await;
    let mut cancelled = 0;
    loop {
        let answer = peer.read().await;
        if answer["id"] == stop {
            break;
        }
        assert_eq!(answer["result"]["operation"]["state"], "cancelled");
        cancelled += 1;
    }
    assert_eq!(cancelled, 50);
}

#[tokio::test(start_paused = true)]
async fn a_connection_that_does_not_say_hello_in_5_seconds_is_closed() {
    let core = core();
    let started = Instant::now();
    let mut peer = Peer::connect(&core.shared, 64 * 1024);
    let answer = peer.read().await;
    assert_eq!(started.elapsed(), Duration::from_secs(5));
    assert_eq!(reason(&answer), "handshake_required");
    assert_eq!(answer["id"], Value::Null);
    assert_eq!(peer.next().await, None);
}

#[tokio::test(start_paused = true)]
async fn a_connection_that_sends_nothing_for_90_seconds_is_closed() {
    let core = core();
    let mut peer = core.peer().await;
    for _ in 0..3 {
        sleep(Duration::from_secs(89)).await;
        peer.ask("core.ping", json!({})).await;
    }
    let started = Instant::now();
    assert_eq!(peer.next().await, None);
    assert_eq!(started.elapsed(), Duration::from_secs(90));
}

#[tokio::test(start_paused = true)]
async fn a_message_that_is_not_read_for_10_seconds_closes_the_connection() {
    let core = core();
    let mut peer = Peer::connect(&core.shared, 64);
    peer.send(
        "core.hello",
        json!({"versions": [3], "client": {"kind": "k", "name": "n", "version": "v"}}),
    )
    .await;
    // the answer does not fit in the stream, and nothing is read
    sleep(Duration::from_millis(9_999)).await;
    settle().await;
    assert!(!peer.served.is_finished());
    // the core then tries to say why, and closes although nothing is read
    sleep(Duration::from_millis(1) + LAST_WORD_WITHIN).await;
    settle().await;
    assert!(peer.served.is_finished());
}

#[tokio::test(start_paused = true)]
async fn a_client_that_reads_again_in_time_learns_that_it_was_too_slow() {
    let core = core();
    let mut peer = Peer::connect(&core.shared, 64);
    peer.send(
        "core.hello",
        json!({"versions": [3], "client": {"kind": "k", "name": "n", "version": "v"}}),
    )
    .await;
    sleep(Duration::from_millis(10_500)).await;
    let part = peer.next().await.unwrap();
    assert!(
        part.is_string(),
        "the part of the message that went: {part}"
    );
    let said = peer.read().await;
    assert_eq!(reason(&said), "too_slow");
    assert_eq!(peer.next().await, None);
}

/// a `core.ping` of exactly `bytes`, its line break included.
fn ping_of(bytes: usize) -> Vec<u8> {
    let start = r#"{"jsonrpc":"2.0","id":7,"method":"core.ping""#;
    let mut line = start.as_bytes().to_vec();
    line.resize(bytes - 2, b' ');
    line.extend_from_slice(b"}\n");
    line
}

#[tokio::test(start_paused = true)]
async fn a_message_of_4_mib_is_read_and_a_longer_one_closes_the_connection() {
    const MOST: usize = 4 * 1024 * 1024;
    let core = core();
    let mut peer = core.peer().await;
    peer.write.write_all(&ping_of(MOST)).await.unwrap();
    assert_eq!(peer.read().await["id"], 7);

    let line = ping_of(MOST + 1);
    // the core stops reading at the limit
    let _ = peer.write.write_all(&line).await;
    let answer = peer.read().await;
    assert_eq!(reason(&answer), "message_too_long");
    assert_eq!(answer["id"], Value::Null);
    assert_eq!(peer.next().await, None);
}

#[tokio::test(start_paused = true)]
async fn a_client_of_no_common_version_may_only_use_what_keeps_its_form() {
    let core = core();
    let mut peer = Peer::connect(&core.shared, 64 * 1024);
    let hello = peer.hello_with(&[4, 5]).await;
    assert_eq!(hello["result"]["version"], 3);
    for method in ["state.get", "events.subscribe", "operations.list"] {
        let answer = peer.ask(method, json!({})).await;
        assert_eq!(reason(&answer), "no_common_version", "{method}");
    }
    assert!(peer.ask("core.ping", json!({})).await["result"].is_object());
    assert!(peer.ask("core.status", json!({})).await["result"].is_object());
    let unknown = peer.ask("operations.get", json!({"operation": "x"})).await;
    assert_eq!(reason(&unknown), "unknown_operation");
    let stopped = peer.ask("core.stop", json!({})).await;
    assert_eq!(stopped["result"]["operation"]["state"], "succeeded");
    assert_eq!(peer.read().await["method"], "core.ending");
}

#[tokio::test(start_paused = true)]
async fn a_stop_answers_and_then_every_connection_is_told_that_the_core_ends() {
    for mode in ["now", "after_jobs", "if_idle"] {
        let core = core();
        let mut peer = core.peer().await;
        let mut watching = core.peer().await;
        let preview = peer
            .ask("core.stop", json!({"mode": mode, "preview": true}))
            .await;
        let nothing = serde_json::to_value(Loss::default()).unwrap();
        assert_eq!(preview["result"], json!({"preview": nothing}), "{preview}");
        assert!(!core.ended.is_finished());

        let stopped = peer.ask("core.stop", json!({"mode": mode})).await;
        let operation = &stopped["result"]["operation"];
        assert_eq!(operation["state"], "succeeded", "{stopped}");
        assert_eq!(operation["method"], "core.stop");
        assert_eq!(operation["mode"], mode);
        assert_eq!(operation["origin"]["name"], "test");
        assert_eq!(operation["result"]["failed_jobs"], json!([]));
        assert_eq!(operation["result"]["leftovers"], json!([]));
        assert_eq!(operation["state_revision"], 1);
        assert!(operation["finished_at"].is_string());
        for connection in [&mut peer, &mut watching] {
            let ending = connection.read().await;
            assert_eq!(ending["method"], "core.ending");
            assert_eq!(ending["params"], json!({"reason": "stopped"}));
            assert_eq!(connection.next().await, None);
        }
        core.ended.await.unwrap();
    }
}

#[tokio::test(start_paused = true)]
async fn the_answers_that_a_core_gave_reach_the_client_before_the_notice() {
    let mut driven = Driven::new(Limits::default());
    let mut peer = Peer::connect(&driven.shared, 64 * 1024);
    peer.hello().await;
    peer.send("operations.wait", json!({"operation": "a-1"}))
        .await;
    peer.send("core.status", json!({})).await;
    let first = driven.call().await;
    let second = driven.call().await;
    // the answers and the end are all there before the connection takes any of them
    second.reply.send(Ok(json!("second")));
    first.reply.send(Ok(json!("first")));
    driven.ending.send_replace(Some("stopped"));
    assert_eq!(peer.read().await["result"], "second");
    assert_eq!(peer.read().await["result"], "first");
    assert_eq!(peer.read().await["method"], "core.ending");
    assert_eq!(peer.next().await, None);
}

#[tokio::test(start_paused = true)]
async fn an_id_that_is_too_long_is_refused_and_not_repeated() {
    let core = core();
    let long = "x".repeat(201);
    let request = json!({"jsonrpc": "2.0", "id": long, "method": "core.ping"}).to_string();
    let refused = |answer: &Value| {
        assert_eq!(answer["id"], Value::Null, "{answer}");
        assert_eq!(answer["error"]["code"], -32600);
        assert_eq!(answer["error"]["data"]["place"], "id");
        assert_eq!(answer["error"]["data"]["category"], "internal");
        assert_eq!(reason(answer), "invalid_message");
        assert!(!answer.to_string().contains(&long));
    };
    let mut peer = core.peer().await;
    peer.send_line(&request).await;
    refused(&peer.read().await);
    peer.ask("core.ping", json!({})).await;
    // before the handshake, it closes the connection.
    let mut early = Peer::connect(&core.shared, 64 * 1024);
    early.send_line(&request).await;
    refused(&early.read().await);
    assert_eq!(early.next().await, None);
}

#[tokio::test(start_paused = true)]
async fn a_refused_handshake_can_be_sent_again_on_the_same_connection() {
    let core = core();
    let mut peer = Peer::connect(&core.shared, 64 * 1024);
    let client = json!({"kind": "gui", "name": "Planted\n", "version": "1"});
    let refused = peer
        .ask("core.hello", json!({"versions": [3], "client": client}))
        .await;
    assert_eq!(reason(&refused), "invalid_parameter");
    assert_eq!(refused["error"]["data"]["place"], "params.client.name");
    assert_eq!(refused["error"]["data"]["category"], "invalid_input");
    assert!(!refused.to_string().contains("Planted"), "{refused}");
    let early = peer.ask("state.get", json!({})).await;
    assert_eq!(reason(&early), "handshake_required");
    assert!(peer.hello().await["result"].is_object());
    assert!(peer.ask("state.get", json!({})).await["result"].is_object());
}

#[tokio::test(start_paused = true)]
async fn the_list_holds_every_operation_with_the_longest_texts_of_its_clients() {
    // the characters that take two bytes each in JSON.
    let longest = ClientInfo {
        kind: "k".repeat(32),
        name: "\"".repeat(64),
        version: "\\".repeat(64),
    };
    let origin = longest.clone();
    let core = Core::start_with(Limits::default(), move |hub| {
        let now = std::time::SystemTime::now();
        for _ in 0..KEPT_FINISHED {
            let id = hub
                .operations
                .start("runners.stop", origin.clone(), None, now);
            let outcome = Outcome {
                state: OperationState::Cancelled,
                result: None,
                cancelled_by: Some(CancelledBy {
                    method: "operations.cancel".to_string(),
                    origin: origin.clone(),
                }),
                state_revision: 1,
            };
            hub.operations.finish(&id, outcome, now).unwrap();
        }
        hub.operations
            .start("runners.stop", origin.clone(), None, now);
    });
    let mut peer = Peer::connect(&core.shared, 64 * 1024);
    let hello = peer
        .ask("core.hello", json!({"versions": [3], "client": longest}))
        .await;
    assert!(hello["result"].is_object(), "{hello}");
    let answer = peer.ask("operations.list", json!({})).await;
    let operations = answer["result"]["operations"].as_array().unwrap();
    assert_eq!(operations.len(), KEPT_FINISHED + 1);
    let texts: usize = operations
        .iter()
        .flat_map(|operation| {
            [
                operation.get("origin"),
                operation.pointer("/cancelled_by/origin"),
            ]
        })
        .flatten()
        .map(|origin| origin.to_string().len())
        .sum();
    assert!(texts > 2 * KEPT_FINISHED * 160, "{texts}");
    assert!(texts < 100 * 1024, "{texts}");
}

#[test]
fn the_published_schemas_have_every_method_that_the_core_serves() {
    let published: Vec<String> = describe()
        .methods
        .into_iter()
        .map(|method| method.name)
        .collect();
    for method in METHODS {
        assert!(published.iter().any(|name| name == method), "{method}");
    }
}

/// whether the client library takes `params` for `P`.
fn taken<P: Params>(params: &Value) -> bool {
    decode::<P>(Some(params)).is_ok()
}

/// the client library holds a copy of four rules of the core, since a client must not
/// carry the code that runs pools.
#[test]
fn the_client_librarys_copies_of_the_cores_rules_agree_with_them() {
    let characters = (0..=0x7f).map(char::from).chain(['é']);
    let texts = characters.flat_map(|c| [c.to_string(), format!("a{c}")]);
    for text in texts.chain([".", "..", "...", ".a", "..a"].map(String::from)) {
        let login = json!({"organization": text});
        assert_eq!(
            taken::<RemoveTokenParams>(&login),
            is_owner(&text),
            "{text:?}"
        );
        let repository = json!({"repository": format!("o/{text}")});
        assert_eq!(
            taken::<RemoveTokenParams>(&repository),
            is_repository(&text),
            "{text:?}"
        );
    }
    // the white space that does not count, and the longest token.
    let most = "a".repeat(MAX_TOKEN_UTF16_UNITS);
    let around = ('\0'..='\u{3000}').chain(['\u{feff}']);
    let tokens = around.flat_map(|c| [c.to_string(), format!("{c}{most}{c}")]);
    for token in tokens.chain([
        most.clone(),
        format!("{most}a"),
        "😀".repeat(MAX_TOKEN_UTF16_UNITS / 2),
        "😀".repeat(MAX_TOKEN_UTF16_UNITS / 2 + 1),
    ]) {
        let params = json!({"organization": "o", "token": token});
        assert_eq!(
            taken::<SetTokenParams>(&params),
            accepted_token(&token).is_ok(),
            "{token:?}"
        );
    }
    for length in [1, 64, 65] {
        let pool = "p".repeat(length);
        let config = TWO_POOLS.replace("name = \"r\"", &format!("name = \"{pool}\""));
        let loss = json!({"accept": {"loss": {"runners": [{"pool": pool, "slot": 1}]}}});
        assert_eq!(
            taken::<StopParams>(&loss),
            state_of(Some(&config)).configuration.status == "valid",
            "{length}"
        );
    }
}

#[tokio::test(start_paused = true)]
async fn a_connection_that_ends_tells_the_hub_after_its_answers_have_nowhere_to_go() {
    let mut driven = Driven::new(Limits::default());
    let mut peer = Peer::connect(&driven.shared, 64 * 1024);
    peer.hello().await;
    peer.send("operations.wait", json!({"operation": "a-1"}))
        .await;
    let held = driven.call().await;
    assert!(!held.reply.to.is_closed());
    peer.write.shutdown().await.unwrap();
    let Peer { served, .. } = peer;
    served.await.unwrap();
    assert!(matches!(driven.calls.try_recv(), Ok(ToHub::Left)));
    assert!(held.reply.to.is_closed());
}

#[tokio::test(start_paused = true)]
async fn a_connection_that_has_not_said_hello_is_told_that_the_core_is_stopping() {
    let driven = Driven::new(Limits::default());
    // one from before the core ends, and one from after
    let early = Peer::connect(&driven.shared, 64 * 1024);
    settle().await;
    driven.ending.send_replace(Some("stopped"));
    let late = Peer::connect(&driven.shared, 64 * 1024);
    for mut peer in [early, late] {
        let told = peer.read().await;
        assert_eq!(told["id"], Value::Null, "{told}");
        assert_eq!(reason(&told), "core_stopping");
        assert_eq!(told["error"]["code"], -32000);
        assert_eq!(peer.next().await, None);
    }
}

#[tokio::test(start_paused = true)]
async fn a_closed_connection_is_served_no_longer() {
    let core = core();
    let mut peer = core.peer().await;
    peer.write.shutdown().await.unwrap();
    let Peer { served, .. } = peer;
    served.await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn a_connection_beyond_the_limit_is_told_and_closed() {
    let (near, far) = tokio::io::duplex(64 * 1024);
    let (read, write) = tokio::io::split(far);
    let refused = tokio::spawn(refuse(read, write, Limits::default()));
    let (read, mut write) = tokio::io::split(near);
    let mut lines = BufReader::new(read).lines();
    let said = lines.next_line().await.unwrap().unwrap();
    let said: Value = serde_json::from_str(&said).unwrap();
    assert_eq!(reason(&said), "too_many_connections");
    assert_eq!(said["error"]["data"]["retry"], "later");
    assert_eq!(said["id"], Value::Null);
    // what it sends is thrown away, and its close ends the connection
    write.write_all(&vec![b'x'; 1024 * 1024]).await.unwrap();
    settle().await;
    assert!(!refused.is_finished());
    let closed = Instant::now();
    write.shutdown().await.unwrap();
    refused.await.unwrap();
    assert_eq!(closed.elapsed(), Duration::ZERO);
    assert_eq!(lines.next_line().await.unwrap(), None);
}

/// a connection that the core ends stays, so that the peer can read why, until the
/// peer closes its end.
#[tokio::test(start_paused = true)]
async fn after_its_last_message_a_connection_ends_when_the_peer_closes() {
    let core = core();
    let mut peer = Peer::connect(&core.shared, 64 * 1024);
    peer.send_line("no request").await;
    assert_eq!(reason(&peer.read().await), "invalid_message");
    settle().await;
    assert!(!peer.served.is_finished());
    let closed = Instant::now();
    peer.write.shutdown().await.unwrap();
    let Peer { served, .. } = peer;
    served.await.unwrap();
    assert_eq!(closed.elapsed(), Duration::ZERO);
}

#[tokio::test(start_paused = true)]
async fn a_peer_that_goes_on_sending_is_closed_10_seconds_after_the_last_message() {
    let core = core();
    let mut peer = Peer::connect(&core.shared, 64 * 1024);
    let sent = Instant::now();
    peer.send_line("no request").await;
    assert_eq!(reason(&peer.read().await), "invalid_message");
    // far more than the stream holds is taken, and no line break ends it
    peer.write
        .write_all(&vec![b'x'; 8 * 1024 * 1024])
        .await
        .unwrap();
    for _ in 0..9 {
        sleep(Duration::from_secs(1)).await;
        peer.send_line("more").await;
    }
    sleep(Duration::from_millis(999)).await;
    settle().await;
    assert!(!peer.served.is_finished());
    assert_eq!(sent.elapsed(), Duration::from_millis(9_999));
    sleep(Duration::from_millis(1)).await;
    settle().await;
    assert!(peer.served.is_finished());
    assert_eq!(peer.next().await, None);
}

/// stands in for the write half of a Windows pipe: a write is taken at once and is
/// under way until the peer reads it or closes, another waits for that one, and a
/// drop does not end it.
#[derive(Clone, Default)]
struct Pipe(Arc<Mutex<PipeState>>);

#[derive(Default)]
struct PipeState {
    under_way: Option<Vec<u8>>,
    read: Vec<u8>,
    closed: bool,
    writer: Option<Waker>,
    dropped: bool,
    /// the half was dropped with a write under way, which leaves the pipe behind.
    left_behind: bool,
}

impl Pipe {
    fn state(&self) -> MutexGuard<'_, PipeState> {
        self.0.lock().unwrap()
    }

    fn writer(&self) -> PipeWriter {
        PipeWriter(self.clone())
    }

    /// the peer reads what is under way; how many bytes that was.
    fn read(&self) -> usize {
        let mut state = self.state();
        let taken = state.under_way.take().unwrap_or_default();
        state.read.extend(&taken);
        if let Some(writer) = state.writer.take() {
            writer.wake();
        }
        taken.len()
    }

    fn close(&self) {
        let mut state = self.state();
        state.closed = true;
        state.under_way = None;
        if let Some(writer) = state.writer.take() {
            writer.wake();
        }
    }
}

struct PipeWriter(Pipe);

impl AsyncWrite for PipeWriter {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        let mut state = self.0.state();
        if state.closed {
            return Poll::Ready(Err(io::ErrorKind::BrokenPipe.into()));
        }
        if state.under_way.is_some() {
            state.writer = Some(cx.waker().clone());
            return Poll::Pending;
        }
        if !buf.is_empty() {
            state.under_way = Some(buf.to_vec());
        }
        Poll::Ready(Ok(buf.len()))
    }

    fn poll_flush(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }

    fn poll_shutdown(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(Ok(()))
    }
}

impl Abandon for PipeWriter {
    fn abandon(&mut self) {}

    fn poll_settled(&mut self, cx: &mut Context<'_>) -> Poll<()> {
        Pin::new(self).poll_write(cx, &[]).map(drop)
    }
}

impl Drop for PipeWriter {
    fn drop(&mut self) {
        let mut state = self.0.state();
        state.dropped = true;
        state.left_behind = state.under_way.is_some();
    }
}

/// a served connection whose write half is a `Pipe`.
struct OverPipe {
    pipe: Pipe,
    write: WriteHalf<DuplexStream>,
    served: tokio::task::JoinHandle<()>,
}

impl OverPipe {
    fn serve(shared: &Arc<Shared>) -> Self {
        let (near, far) = tokio::io::duplex(64 * 1024);
        let (read, _) = tokio::io::split(far);
        let pipe = Pipe::default();
        let served = tokio::spawn(serve(read, pipe.writer(), Arc::clone(shared)));
        let (_, write) = tokio::io::split(near);
        Self {
            pipe,
            write,
            served,
        }
    }

    async fn send(&mut self, line: &str) {
        self.write.write_all(line.as_bytes()).await.unwrap();
        self.write.write_all(b"\n").await.unwrap();
        settle().await;
    }

    async fn request(&mut self, id: u64, method: &str, params: Value) {
        let request = json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params});
        self.send(&request.to_string()).await;
    }
}

#[tokio::test(start_paused = true)]
async fn a_connection_with_a_write_under_way_stays_until_the_peer_reads_or_closes() {
    for reads in [true, false] {
        let mut driven = Driven::new(Limits::default());
        let mut held = OverPipe::serve(&driven.shared);
        let client = json!({"kind": "k", "name": "n", "version": "v"});
        let hello = json!({"versions": [3], "client": client});
        held.request(1, "core.hello", hello).await;
        assert!(held.pipe.read() > 0);
        let wanted = json!({"operation": "a-1"});
        held.request(2, "operations.wait", wanted).await;
        let wait = driven.call().await;
        // the first answer is under way, and the second waits for it
        held.request(3, "core.ping", json!({})).await;
        held.request(4, "core.ping", json!({})).await;
        assert_eq!(driven.state.receiver_count(), 2);

        // the limit, and the time for a last word
        sleep(Duration::from_secs(11)).await;
        settle().await;
        // the session is over, with what the hub held for it
        assert!(matches!(driven.calls.try_recv(), Ok(ToHub::Left)));
        assert!(wait.reply.to.is_closed());
        assert_eq!(driven.state.receiver_count(), 1);

        // what still arrives is thrown away, and the connection stays
        held.write
            .write_all(&vec![b'x'; 1024 * 1024])
            .await
            .unwrap();
        sleep(Duration::from_secs(3600)).await;
        settle().await;
        assert!(!held.served.is_finished());
        assert!(!held.pipe.state().dropped);

        if reads {
            held.pipe.read();
        } else {
            held.pipe.close();
        }
        settle().await;
        assert!(held.served.is_finished());
        assert!(!held.pipe.state().left_behind);
        if reads {
            // the hello's answer and the first ping's; the one behind them is gone
            let read = String::from_utf8(held.pipe.state().read.clone()).unwrap();
            assert_eq!(read.lines().count(), 2, "{read}");
        }
    }
}

#[tokio::test(start_paused = true)]
async fn a_last_message_that_is_under_way_keeps_the_connection_past_the_limit() {
    let core = core();
    let mut served = OverPipe::serve(&core.shared);
    served.send("no request").await;

    let (_near, far) = tokio::io::duplex(64 * 1024);
    let (read, _) = tokio::io::split(far);
    let refused_pipe = Pipe::default();
    let refused = tokio::spawn(refuse(read, refused_pipe.writer(), Limits::default()));

    sleep(Duration::from_secs(3600)).await;
    settle().await;
    for (task, pipe) in [(&served.served, &served.pipe), (&refused, &refused_pipe)] {
        assert!(!task.is_finished());
        pipe.read();
        settle().await;
        assert!(task.is_finished());
        assert!(!pipe.state().left_behind);
    }

    // one that is read in time, by a peer that does not close, ends at the limit
    let mut read_in_time = OverPipe::serve(&core.shared);
    read_in_time.send("no request").await;
    read_in_time.pipe.read();
    sleep(Duration::from_millis(9_999)).await;
    settle().await;
    assert!(!read_in_time.served.is_finished());
    sleep(Duration::from_millis(1)).await;
    settle().await;
    assert!(read_in_time.served.is_finished());
}

#[tokio::test(start_paused = true)]
async fn a_message_is_written_in_pieces_under_one_time_limit() {
    let pipe = Pipe::default();
    let (frames, queued) = mpsc::channel(1);
    let limit = Duration::from_secs(10);
    let writing = tokio::spawn(write_frames(pipe.writer(), queued, limit, pending::<()>()));
    let message: Vec<u8> = (0..200_000_u32).map(|n| (n % 251) as u8).collect();
    let frame = |line: &[u8]| Frame {
        line: line.to_vec(),
        last: false,
    };

    assert!(frames.send(frame(&message)).await.is_ok());
    let mut pieces = Vec::new();
    loop {
        settle().await;
        match pipe.read() {
            0 => break,
            piece => pieces.push(piece),
        }
    }
    assert_eq!(pieces, [PIECE, PIECE, PIECE, message.len() - 3 * PIECE]);
    assert_eq!(pipe.state().read, message);

    // a piece every 4 s does not move the limit of the whole
    assert!(frames.send(frame(&message)).await.is_ok());
    settle().await;
    for _ in 0..2 {
        sleep(Duration::from_secs(4)).await;
        pipe.read();
        settle().await;
    }
    // at 10 s the message is late, and the last word has 1 s more
    sleep(Duration::from_millis(2_999)).await;
    settle().await;
    assert!(!frames.is_closed());
    sleep(Duration::from_millis(1)).await;
    settle().await;
    assert!(frames.is_closed());
    assert!(!writing.is_finished());
    pipe.read();
    writing.await.unwrap();
}
