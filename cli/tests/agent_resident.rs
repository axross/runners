//! the resident agent on fake seams: stop, start, quit, build and staying up, behind
//! its real channel.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]
mod support;

use std::future::Future;
use std::rc::Rc;
use std::time::{Duration, Instant};

use marshal_cli::agent::machine::{EXECUTABLE_CHANGED, Launch, QUIT};
use marshal_cli::agent::{AgentOptions, run};
use marshal_cli::build::{GoldenVmOutcome, GoldenVmProgress};
use marshal_cli::instance::lifecycle::StopTimes;
use marshal_cli::profile::{Os, Profile};
use marshal_cli::runtime::fake::Call;
use serde_json::{Value, json};
use support::agent::{Conn, ONE_POOL, ONE_POOL_TOML, Raw, Rig, TOKEN, TWO_POOLS};
use tokio::sync::Notify;

fn running_rig() -> Rig {
    let rig = Rig::new(ONE_POOL);
    rig.store_token("o", "r", TOKEN);
    rig.hold_jobs();
    rig
}

fn ran(rig: &Rig) -> usize {
    rig.backend
        .calls()
        .iter()
        .filter(|call| matches!(call, Call::RunContainer(_)))
        .count()
}

#[tokio::test(flavor = "current_thread")]
async fn it_runs_a_pool_and_quits() {
    let rig = running_rig();
    let rig = &rig;
    let (ended, ()) = rig
        .drive(Launch::Running, |conn| async move {
            let snapshot = conn.until_runner_runs().await;
            assert_eq!(snapshot.agent.state, "running");
            assert_eq!(snapshot.pools[0].state, "running");
            rig.mark_running();
            let answer = conn.ok("quit").await;
            assert_eq!(answer["state"], "quitting");
        })
        .await;
    assert_eq!(ended.reason, QUIT);
    assert!(ended.containers_removed);
    assert!(rig.lock_is_free());
}

#[tokio::test(flavor = "current_thread")]
async fn stop_all_stops_the_runners_and_start_all_starts_them_again() {
    let rig = running_rig();
    let rig = &rig;
    let (ended, ()) = rig
        .drive(Launch::Running, |conn| async move {
            conn.until_runner_runs().await;
            rig.mark_running();
            let answer = conn.ok("stop_all").await;
            assert_eq!(answer["state"], "stopped");
            let snapshot = conn.status().await;
            assert_eq!(snapshot.agent.state, "stopped");
            assert_eq!(snapshot.agent.reason.unwrap().code, "by_you");
            assert_eq!(snapshot.runners_up, 0);
            // a stop while stopped is answered and changes nothing
            assert_eq!(conn.ok("stop_all").await["state"], "stopped");

            let answer = conn.ok("start_all").await;
            assert_eq!(answer["state"], "resuming");
            conn.until_runner_runs().await;
            // a start while running is answered and changes nothing
            assert_eq!(conn.ok("start_all").await["state"], "running");
            assert_eq!(ran(rig), 2);
            rig.mark_running();
            conn.ok("quit").await;
        })
        .await;
    assert!(ended.containers_removed);
}

#[tokio::test(flavor = "current_thread")]
async fn an_agent_launched_stopped_runs_nothing_until_it_is_told_to() {
    let rig = running_rig();
    let rig = &rig;
    let (_, ()) = rig
        .drive(Launch::Stopped, |conn| async move {
            let snapshot = conn.status().await;
            assert_eq!(snapshot.agent.state, "stopped");
            assert_eq!(snapshot.agent.reason.unwrap().code, "by_you");
            assert_eq!(snapshot.pools[0].state, "stopped");
            assert_eq!(ran(rig), 0);
            conn.ok("start_all").await;
            conn.until_runner_runs().await;
            rig.mark_running();
            conn.ok("quit").await;
        })
        .await;
}

#[tokio::test(flavor = "current_thread")]
async fn quit_from_the_stopped_state_ends_the_agent_and_frees_the_lock_within_a_second() {
    let rig = Rig::new(ONE_POOL);
    let rig = &rig;
    let (_, sent) = rig
        .drive(Launch::Stopped, |conn| async move {
            let sent = Instant::now();
            conn.ok("quit").await;
            sent
        })
        .await;
    let ended_in = rig.ended_within(sent);
    assert!(
        ended_in < Duration::from_secs(1),
        "the agent ended {ended_in:?} after quit was sent"
    );
    assert!(rig.lock_is_free());
}

#[tokio::test(flavor = "current_thread")]
async fn quit_ends_the_agent_while_a_connection_leaves_its_messages_unread() {
    let rig = running_rig();
    let rig = &rig;
    let (ended, ()) = rig
        .drive(Launch::Running, |conn| async move {
            conn.until_runner_runs().await;
            // the raw stream is never read after the subscription is asked for, unlike
            // the library's client, which drains its socket
            let mut stalled = Raw::hello(&conn.roots).await;
            stalled
                .request(1, "subscribe", json!({"topic": "state"}))
                .await;
            for _ in 0..20 {
                conn.set_token("o/r", TOKEN).await.unwrap();
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            rig.mark_running();
            conn.ok("quit").await;
            drop(stalled);
        })
        .await;
    assert_eq!(ended.reason, QUIT);
    assert!(rig.lock_is_free());
}

#[tokio::test(flavor = "current_thread")]
async fn the_agent_ends_by_itself_when_its_executable_is_renamed() {
    let rig = running_rig();
    let file = rig.root.path().join("marshal-under-test");
    std::fs::write(&file, b"v1").unwrap();
    *rig.executable.borrow_mut() = Some(file.clone());
    let rig = &rig;
    let renamed = file.with_extension("old");
    let started = Instant::now();
    let (ended, ()) = rig
        .drive(Launch::Running, |mut conn| async move {
            conn.until_runner_runs().await;
            conn.client.subscribe().await.unwrap();
            rig.mark_running();
            std::fs::rename(&file, &renamed).unwrap();
            let mut ending = None;
            while ending.is_none() {
                if let marshal_cli::agent::Push::Ending { reason, .. } = conn.push().await {
                    ending = Some(reason);
                }
            }
            assert_eq!(ending.unwrap(), EXECUTABLE_CHANGED);
        })
        .await;
    assert_eq!(ended.reason, EXECUTABLE_CHANGED);
    assert!(started.elapsed() < Duration::from_secs(5));
    assert!(rig.lock_is_free());
}

#[tokio::test(flavor = "current_thread")]
async fn the_agent_logs_when_it_cannot_watch_its_executable() {
    let rig = Rig::new(ONE_POOL);
    *rig.executable.borrow_mut() = Some(rig.root.path().join("no-such-executable"));
    let rig = &rig;
    let (_, ()) = rig
        .drive(Launch::Stopped, |conn| async move {
            conn.ok("quit").await;
        })
        .await;
    assert!(
        rig.log
            .lines()
            .iter()
            .any(|line| line.contains("cannot watch") && line.contains("no-such-executable")),
        "{:?}",
        rig.log.lines()
    );
}

fn log_files(rig: &Rig) -> Vec<std::ffi::OsString> {
    std::fs::read_dir(rig.roots.log_directory())
        .map(|entries| entries.map(|entry| entry.unwrap().file_name()).collect())
        .unwrap_or_default()
}

#[tokio::test(flavor = "current_thread")]
async fn a_second_agent_is_refused_while_the_first_holds_the_lock() {
    let rig = Rig::new(ONE_POOL);
    let rig = &rig;
    let (_, ()) = rig
        .drive(Launch::Stopped, |conn| async move {
            let before = conn.status().await;
            let logs = log_files(rig);
            let root = rig.root.path().to_path_buf();

            let (code, stderr) = tokio::task::spawn_blocking(move || {
                let mut options = AgentOptions::new(Launch::Stopped);
                options.test_root = Some(&root);
                let mut stderr = Vec::new();
                let code = run(options, &mut stderr);
                (code, String::from_utf8(stderr).unwrap())
            })
            .await
            .unwrap();

            assert_eq!(code, 1, "{stderr}");
            assert!(stderr.contains("instance lock"), "{stderr}");
            assert_eq!(log_files(rig), logs, "the refused agent wrote a log");
            assert!(!rig.lock_is_free(), "the first agent still holds the lock");
            assert_eq!(conn.status().await, before);
            conn.ok("quit").await;
        })
        .await;
}

// staying up -----------------------------------------------------------------------

async fn stays_up_stopped(config: Option<&str>, code: &str) {
    let rig = Rig::new(ONE_POOL);
    match config {
        Some(text) => rig.write_toml(text),
        None => rig.remove("config.json"),
    }
    let rig = &rig;
    let code = code.to_string();
    let (ended, ()) = rig
        .drive(Launch::Running, |conn| async move {
            let snapshot = conn.until_state("stopped").await;
            assert_eq!(snapshot.agent.reason.unwrap().code, code);
            // it still answers, and a start after a repair works
            conn.ok("status").await;
            conn.ok("quit").await;
        })
        .await;
    assert_eq!(ended.reason, QUIT);
}

#[tokio::test(flavor = "current_thread")]
async fn it_stays_up_without_a_configuration() {
    stays_up_stopped(None, "no_configuration").await;
}

#[tokio::test(flavor = "current_thread")]
async fn it_stays_up_with_an_invalid_configuration() {
    stays_up_stopped(Some("not = [toml"), "invalid_configuration").await;
}

#[tokio::test(flavor = "current_thread")]
async fn it_stays_up_when_the_image_is_missing() {
    let rig = Rig::new(ONE_POOL);
    rig.backend
        .state
        .borrow_mut()
        .image_answers
        .push_back(marshal_cli::image::check::ImageCheck::Missing);
    let rig = &rig;
    let (_, ()) = rig
        .drive(Launch::Running, |conn| async move {
            let snapshot = conn.until_state("stopped").await;
            assert_eq!(snapshot.agent.reason.unwrap().code, "image_unusable");
            conn.ok("quit").await;
        })
        .await;
}

#[tokio::test(flavor = "current_thread")]
async fn it_stays_up_when_no_pool_can_start() {
    // no token is stored, so the only pool is skipped
    let rig = Rig::new(ONE_POOL);
    let rig = &rig;
    let (_, ()) = rig
        .drive(Launch::Running, |conn| async move {
            let snapshot = conn.until_state("stopped").await;
            assert_eq!(snapshot.agent.reason.unwrap().code, "no_pool_started");
            // a pool skipped for good is listed stopped, and keeps why
            assert_eq!(snapshot.pools[0].state, "stopped");
            assert!(
                snapshot.pools[0]
                    .reason
                    .as_deref()
                    .unwrap()
                    .contains("no token")
            );
            conn.ok("quit").await;
        })
        .await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_start_after_a_repair_runs_the_pools() {
    let rig = Rig::new(ONE_POOL);
    rig.write_toml("not = [toml");
    rig.store_token("o", "r", TOKEN);
    rig.hold_jobs();
    let rig = &rig;
    let (_, ()) = rig
        .drive(Launch::Running, |conn| async move {
            conn.until_state("stopped").await;
            rig.write_toml(ONE_POOL_TOML);
            let answer = conn.ok("start_all").await;
            assert_eq!(answer["state"], "resuming");
            conn.until_runner_runs().await;
            rig.mark_running();
            conn.ok("quit").await;
        })
        .await;
}

// start_all names why it could not start ------------------------------------------

#[tokio::test(flavor = "current_thread")]
async fn start_all_answers_stopped_with_the_reason_when_it_cannot_load_or_use_the_image() {
    // the agent holds no configuration, so a start that finds none or an invalid one
    // stops
    let rig = Rig::new(ONE_POOL);
    rig.remove("config.json");
    rig.store_token("o", "r", TOKEN);
    rig.hold_jobs();
    let rig = &rig;
    let (_, ()) = rig
        .drive(Launch::Stopped, |conn| async move {
            let answer = conn.ok("start_all").await;
            assert_eq!(answer["state"], "stopped");
            assert_eq!(answer["reason"]["code"], "no_configuration");
            assert!(
                answer["reason"]["message"]
                    .as_str()
                    .unwrap()
                    .ends_with("config.toml"),
                "{answer}"
            );

            rig.write_toml("not = [toml");
            let answer = conn.ok("start_all").await;
            assert_eq!(answer["state"], "stopped");
            assert_eq!(answer["reason"]["code"], "invalid_configuration");

            rig.write_toml(ONE_POOL_TOML);
            rig.backend
                .state
                .borrow_mut()
                .image_answers
                .push_back(marshal_cli::image::check::ImageCheck::Missing);
            let answer = conn.ok("start_all").await;
            assert_eq!(answer["state"], "stopped");
            assert_eq!(answer["reason"]["code"], "image_unusable");
            assert_eq!(ran(rig), 0);

            // all repaired: it resumes, and the snapshot says when it runs
            let answer = conn.ok("start_all").await;
            assert_eq!(answer["state"], "resuming");
            conn.until_runner_runs().await;
            rig.mark_running();
            conn.ok("quit").await;
        })
        .await;
}

#[tokio::test(flavor = "current_thread")]
async fn start_all_does_not_claim_running_for_pools_that_cannot_start() {
    // every pool lacks a token: the answer is resuming, and the snapshot carries the
    // outcome, never running
    let rig = Rig::new(ONE_POOL);
    let rig = &rig;
    let (_, ()) = rig
        .drive(Launch::Stopped, |conn| async move {
            let mut watcher = conn.another().await;
            watcher.client.subscribe().await.unwrap();
            let answer = conn.ok("start_all").await;
            assert_eq!(answer["state"], "resuming");
            let snapshot = conn.until_state("stopped").await;
            assert_eq!(snapshot.agent.reason.unwrap().code, "no_pool_started");
            while let marshal_cli::agent::Push::Event { snapshot, .. } = watcher.push().await {
                assert_ne!(snapshot.agent.state, "running", "it never ran");
                if snapshot.agent.state == "stopped" && snapshot.agent.reason.is_some() {
                    break;
                }
            }
            conn.ok("quit").await;
        })
        .await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_started_agent_is_running_once_its_pools_are_up() {
    let rig = Rig::new(ONE_POOL);
    rig.store_token("o", "r", TOKEN);
    rig.hold_jobs();
    let rig = &rig;
    let (_, ()) = rig
        .drive(Launch::Stopped, |conn| async move {
            conn.ok("start_all").await;
            let snapshot = conn.until_runner_runs().await;
            assert_eq!(snapshot.agent.state, "running");
            rig.mark_running();
            conn.ok("quit").await;
        })
        .await;
}

// resuming ---------------------------------------------------------------------------

/// which part of resuming the fake Docker holds: the image check that comes first, or
/// the wait for Docker that comes after the configuration is read.
#[derive(Clone, Copy, Debug)]
enum Held {
    ImageCheck,
    Availability,
}

fn resuming_rig(held: Held) -> Rig {
    let rig = Rig::new(ONE_POOL);
    rig.store_token("o", "r", TOKEN);
    rig.hold_jobs();
    let gate = Some(Rc::new(Notify::new()));
    let mut state = rig.backend.state.borrow_mut();
    match held {
        Held::ImageCheck => state.image_gate = gate,
        Held::Availability => state.available_gate = gate,
    }
    drop(state);
    rig
}

const HELD: [Held; 2] = [Held::ImageCheck, Held::Availability];

#[tokio::test(flavor = "current_thread")]
async fn start_all_and_build_are_busy_while_the_agent_resumes() {
    for held in HELD {
        let rig = resuming_rig(held);
        let rig = &rig;
        let (_, ()) = rig
            .drive(Launch::Running, |conn| async move {
                conn.until_state("resuming").await;
                assert_eq!(
                    conn.code("start_all", Value::Null).await,
                    "busy",
                    "{held:?}"
                );
                let error = match conn.call("build", Value::Null).await {
                    Err(marshal_cli::agent::CallError::Agent(body)) => body,
                    other => panic!("{held:?}: build was not refused: {other:?}"),
                };
                assert_eq!(error.code, "busy", "{held:?}");
                assert!(error.message.contains("resuming"), "{}", error.message);
                // what does not change the state is still answered
                assert_eq!(conn.status().await.agent.state, "resuming");
                conn.ok("quit").await;
            })
            .await;
    }
}

#[tokio::test(flavor = "current_thread")]
async fn stop_all_abandons_a_resume_and_leaves_the_agent_stopped_by_you() {
    for held in HELD {
        let rig = resuming_rig(held);
        let rig = &rig;
        let (_, ()) = rig
            .drive(Launch::Running, |conn| async move {
                conn.until_state("resuming").await;
                assert_eq!(conn.ok("stop_all").await["state"], "stopped", "{held:?}");
                let snapshot = conn.status().await;
                assert_eq!(snapshot.agent.state, "stopped", "{held:?}");
                assert_eq!(snapshot.agent.reason.unwrap().code, "by_you");
                assert_eq!(ran(rig), 0, "{held:?}: a job container was run");
                conn.ok("quit").await;
            })
            .await;
    }
}

#[tokio::test(flavor = "current_thread")]
async fn quit_abandons_a_resume_and_ends_the_agent() {
    for held in HELD {
        let rig = resuming_rig(held);
        let rig = &rig;
        let (ended, ()) = rig
            .drive(Launch::Running, |conn| async move {
                conn.until_state("resuming").await;
                assert_eq!(conn.ok("quit").await["state"], "quitting", "{held:?}");
            })
            .await;
        assert_eq!(ended.reason, QUIT, "{held:?}");
        assert!(rig.lock_is_free(), "{held:?}");
    }
}

// build ----------------------------------------------------------------------------

#[tokio::test(flavor = "current_thread")]
async fn build_reports_building_with_its_start_and_ends_ready() {
    let rig = Rig::new(ONE_POOL);
    rig.builder.hold.set(true);
    let rig = &rig;
    let (_, ()) = rig
        .drive(Launch::Stopped, |conn| async move {
            let answer = conn.ok("build").await;
            assert_eq!(answer["state"], "building");
            assert!(answer["started"].as_u64().unwrap() > 0);
            let snapshot = conn.status().await;
            assert_eq!(snapshot.agent.state, "building");
            assert_eq!(snapshot.agent.build.unwrap().outcome, "building");
            assert_eq!(conn.code("start_all", Value::Null).await, "busy");
            assert_eq!(conn.code("build", Value::Null).await, "busy");
            rig.builder.release.notify_one();
            let snapshot = conn.until_state("stopped").await;
            // the outcome is in `build`; the reason the agent is stopped for is unchanged
            assert_eq!(snapshot.agent.reason.unwrap().code, "by_you");
            let build = snapshot.agent.build.unwrap();
            assert_eq!(build.outcome, "ready");
            assert!(build.finished.is_some());
            conn.ok("quit").await;
        })
        .await;
    assert_eq!(*rig.builder.images.borrow(), ["actions-runner:local"]);
}

#[tokio::test(flavor = "current_thread")]
async fn a_build_of_two_golden_vms_names_both_from_its_start_and_ends_each_with_its_own_outcome() {
    let rig = Rig::new(ONE_POOL);
    rig.builder.hold.set(true);
    let vm = |name: &str, outcome| GoldenVmProgress {
        name: name.to_string(),
        outcome,
    };
    *rig.builder.golden_at_start.borrow_mut() = vec![
        vm("actions-runner:local", GoldenVmOutcome::Building),
        vm("golden macOS VM", GoldenVmOutcome::Building),
    ];
    *rig.builder.golden_at_end.borrow_mut() = vec![
        vm("actions-runner:local", GoldenVmOutcome::Built),
        vm(
            "golden macOS VM",
            GoldenVmOutcome::Failed("no disk space".to_string()),
        ),
    ];
    let rig = &rig;
    let (_, ()) = rig
        .drive(Launch::Stopped, |conn| async move {
            conn.ok("build").await;
            let golden = |snapshot: marshal_cli::agent::snapshot::Snapshot| {
                snapshot
                    .agent
                    .build
                    .unwrap()
                    .golden_vms
                    .into_iter()
                    .map(|golden| (golden.name, golden.outcome, golden.message))
                    .collect::<Vec<_>>()
            };
            let (linux, macos) = (
                "actions-runner:local".to_string(),
                "golden macOS VM".to_string(),
            );
            assert_eq!(
                golden(conn.status().await),
                [
                    (linux.clone(), "building".to_string(), None),
                    (macos.clone(), "building".to_string(), None)
                ]
            );
            rig.builder.release.notify_one();
            let ended = golden(conn.until_state("stopped").await);
            assert_eq!(
                ended,
                [
                    (linux, "ready".to_string(), None),
                    (
                        macos,
                        "failed".to_string(),
                        Some("no disk space".to_string())
                    )
                ]
            );
            conn.ok("quit").await;
        })
        .await;
}

fn golden(name: &str, outcome: GoldenVmOutcome) -> GoldenVmProgress {
    GoldenVmProgress {
        name: name.to_string(),
        outcome,
    }
}

/// each golden VM of a snapshot's build as `(name, outcome, message)`.
fn golden_vms(snapshot: marshal_cli::agent::snapshot::Snapshot) -> Vec<(String, String, String)> {
    snapshot
        .agent
        .build
        .unwrap()
        .golden_vms
        .into_iter()
        .map(|golden| {
            (
                golden.name,
                golden.outcome,
                golden.message.unwrap_or_default(),
            )
        })
        .collect()
}

fn named(name: &str, outcome: &str, message: &str) -> (String, String, String) {
    (name.to_string(), outcome.to_string(), message.to_string())
}

#[tokio::test(flavor = "current_thread")]
async fn a_one_vm_build_names_its_golden_vm_building_and_then_ready() {
    let rig = Rig::new(ONE_POOL);
    rig.builder.hold.set(true);
    let linux = "actions-runner:local";
    *rig.builder.golden_at_start.borrow_mut() = vec![golden(linux, GoldenVmOutcome::Building)];
    *rig.builder.golden_at_end.borrow_mut() = vec![golden(linux, GoldenVmOutcome::Built)];
    let rig = &rig;
    let (_, ()) = rig
        .drive(Launch::Stopped, |conn| async move {
            conn.ok("build").await;
            assert_eq!(
                golden_vms(conn.status().await),
                [named(linux, "building", "")]
            );
            rig.builder.release.notify_one();
            let ended = golden_vms(conn.until_state("stopped").await);
            assert_eq!(ended, [named(linux, "ready", "")]);
            conn.ok("quit").await;
        })
        .await;
}

#[tokio::test(flavor = "current_thread")]
async fn the_first_snapshot_of_a_build_names_its_golden_vms_and_a_build_that_fails_before_any_report_fails_each_with_its_message()
 {
    let rig = Rig::new(ONE_POOL);
    rig.builder.hold.set(true);
    let (linux, macos) = ("actions-runner:local", "golden macOS VM");
    *rig.builder.covers.borrow_mut() = vec![
        golden(linux, GoldenVmOutcome::Building),
        golden(macos, GoldenVmOutcome::Building),
    ];
    rig.builder
        .results
        .borrow_mut()
        .push_back(Err("the definition cannot be read".to_string()));
    let rig = &rig;
    let (_, ()) = rig
        .drive(Launch::Stopped, |conn| async move {
            conn.ok("build").await;
            // the builder has reported nothing: the list is the seed the agent made
            let first = conn.until_state("building").await;
            assert_eq!(
                golden_vms(first),
                [named(linux, "building", ""), named(macos, "building", "")]
            );
            rig.builder.release.notify_one();
            let ended = conn.until_state("stopped").await;
            let message = "the definition cannot be read";
            assert_eq!(
                golden_vms(ended),
                [
                    named(linux, "failed", message),
                    named(macos, "failed", message)
                ]
            );
            conn.ok("quit").await;
        })
        .await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_build_the_exit_deadline_abandons_settles_its_golden_vms_as_cancelled_and_not_started() {
    let rig = Rig::new(ONE_POOL);
    rig.builder.hold.set(true);
    rig.builder.ignore_stop.set(true);
    rig.times.set(marshal_cli::instance::lifecycle::StopTimes {
        exit_deadline: Duration::from_millis(300),
        ..marshal_cli::instance::lifecycle::StopTimes::default()
    });
    let (linux, macos) = ("actions-runner:local", "golden macOS VM");
    let both = vec![
        golden(linux, GoldenVmOutcome::Building),
        golden(macos, GoldenVmOutcome::Building),
    ];
    *rig.builder.covers.borrow_mut() = both.clone();
    *rig.builder.golden_at_start.borrow_mut() = both;
    let rig = &rig;
    let (_, ()) = rig
        .drive(Launch::Stopped, |conn| async move {
            conn.ok("build").await;
            conn.ok("stop_all").await;
            let snapshot = conn.status().await;
            assert_eq!(snapshot.agent.build.as_ref().unwrap().outcome, "cancelled");
            assert_eq!(
                golden_vms(snapshot),
                [
                    named(linux, "cancelled", ""),
                    named(macos, "not_started", "")
                ]
            );
            conn.ok("quit").await;
        })
        .await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_build_records_the_golden_macos_vm_it_leaves_so_the_snapshot_drops_the_old_one() {
    let rig = Rig::new(ONE_POOL);
    let golden_name = |snapshot: &marshal_cli::agent::snapshot::Snapshot| {
        let image = snapshot
            .images
            .iter()
            .find(|image| image.name == "golden macOS VM")
            .expect("the golden macOS VM's entry");
        image
            .lines
            .iter()
            .find(|line| line.name == "name")
            .unwrap()
            .value
            .clone()
    };
    let (old, new) = (
        "marshal-golden-macos-g1-r2.337.0-20260101000000",
        "marshal-golden-macos-g1-r2.337.0-20260110000000",
    );
    let rig = &rig;
    let (_, ()) = rig
        .drive(Launch::Stopped, |conn| async move {
            rig.backend.state.borrow_mut().golden_macos = Some(Some(old.to_string()));
            conn.ok("build").await;
            assert_eq!(golden_name(&conn.until_state("stopped").await), old);
            rig.backend.state.borrow_mut().golden_macos = Some(Some(new.to_string()));
            conn.ok("build").await;
            assert_eq!(golden_name(&conn.until_state("stopped").await), new);
            conn.ok("quit").await;
        })
        .await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_build_that_reports_no_golden_vms_puts_no_key_for_them_in_its_snapshot() {
    let rig = Rig::new(ONE_POOL);
    let rig = &rig;
    let (_, ()) = rig
        .drive(Launch::Stopped, |conn| async move {
            conn.ok("build").await;
            let snapshot = conn.until_state("stopped").await;
            let build = snapshot.agent.build.unwrap();
            assert_eq!(build.outcome, "ready");
            let wire = serde_json::to_value(&build).unwrap();
            assert!(wire.get("golden_vms").is_none(), "{wire}");
            conn.ok("quit").await;
        })
        .await;
}

#[tokio::test(flavor = "current_thread")]
async fn on_axmc_the_linux_pool_runs_on_the_default_image() {
    let rig = Rig::new(ONE_POOL);
    rig.remove("config.json");
    rig.profile.set(Profile::Axmc);
    rig.write_toml(
        "schema_version = 1\nrouting_label = \"axmc\"\n\n[budget]\ncpus = 8\nmemory_gb = 32\n\
         disk_gb = 180\n\n[[pool]]\nname = \"r\"\nrepository = \"o/r\"\nrunners = 1\n\
         os = \"linux\"\ndisk_gb = 40\n",
    );
    rig.store_token("o", "r", TOKEN);
    rig.hold_jobs();
    let rig = &rig;
    let (ended, ()) = rig
        .drive(Launch::Running, |conn| async move {
            conn.until_runner_runs().await;
            rig.mark_running();
            conn.ok("quit").await;
        })
        .await;
    assert_eq!(ended.reason, QUIT);
    let images: Vec<String> = rig
        .backend
        .calls()
        .into_iter()
        .filter_map(|call| match call {
            Call::RunContainer(spec) => Some(spec.image),
            _ => None,
        })
        .collect();
    assert_eq!(images, ["actions-runner:local"]);
}

/// Build on axmc makes the golden VMs of every configured pool, as `build` does, so it
/// is told about the macOS pool as well as the Linux one.
#[tokio::test(flavor = "current_thread")]
async fn on_axmc_build_is_given_the_linux_and_the_macos_pools() {
    let rig = Rig::new(ONE_POOL);
    rig.remove("config.json");
    rig.profile.set(Profile::Axmc);
    rig.write_toml(
        "schema_version = 1\nrouting_label = \"axmc\"\n\n[budget]\ncpus = 8\nmemory_gb = 32\n\
         disk_gb = 240\n\n[[pool]]\nname = \"r\"\nrepository = \"o/r\"\nrunners = 1\n\
         os = \"linux\"\ndisk_gb = 40\n\n[[pool]]\nname = \"m\"\nrepository = \"o/m\"\n\
         runners = 1\nos = \"macos\"\ncpus = 4\nmemory_gb = 16\ndisk_gb = 60\n",
    );
    let rig = &rig;
    let (_, ()) = rig
        .drive(Launch::Stopped, |conn| async move {
            conn.ok("build").await;
            let snapshot = conn.until_state("stopped").await;
            assert_eq!(snapshot.agent.build.unwrap().outcome, "ready");
            conn.ok("quit").await;
        })
        .await;
    assert_eq!(*rig.builder.images.borrow(), ["actions-runner:local"]);
    assert_eq!(
        *rig.builder.pools.borrow(),
        [vec![
            ("r".to_string(), Os::Linux),
            ("m".to_string(), Os::Macos)
        ]]
    );
}

/// a rig whose build ends ready once released, and whose image check after it waits
/// for a permit that no test gives.
fn image_check_after_a_build_rig() -> Rig {
    let rig = Rig::new(ONE_POOL);
    rig.builder.hold.set(true);
    rig.backend.state.borrow_mut().image_gate = Some(Rc::new(Notify::new()));
    rig
}

/// starts a build, lets it end ready and waits until the image check that follows is
/// waiting.
async fn until_the_image_check_after_a_build_waits(conn: &Conn, rig: &Rig) {
    conn.ok("build").await;
    rig.builder.release.notify_one();
    let started = Instant::now();
    while rig.backend.state.borrow().image_checks.is_empty() {
        assert!(
            started.elapsed() < Duration::from_secs(5),
            "the image was not checked after the build"
        );
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

/// `future`'s output, or a failure when the agent has not answered within a second.
async fn answered_within_a_second<T>(what: &str, future: impl Future<Output = T>) -> T {
    tokio::time::timeout(Duration::from_secs(1), future)
        .await
        .unwrap_or_else(|_| panic!("{what} was not answered within a second"))
}

#[tokio::test(flavor = "current_thread")]
async fn status_shows_the_build_while_the_image_is_checked_after_a_build() {
    let rig = image_check_after_a_build_rig();
    let rig = &rig;
    let (_, ()) = rig
        .drive(Launch::Stopped, |conn| async move {
            until_the_image_check_after_a_build_waits(&conn, rig).await;
            let snapshot = answered_within_a_second("status", conn.client.status())
                .await
                .unwrap();
            assert_eq!(snapshot.agent.state, "building");
            assert_eq!(snapshot.agent.build.unwrap().outcome, "building");
            conn.ok("quit").await;
        })
        .await;
}

#[tokio::test(flavor = "current_thread")]
async fn start_all_and_build_are_busy_while_the_image_is_checked_after_a_build() {
    let rig = image_check_after_a_build_rig();
    let rig = &rig;
    let (_, ()) = rig
        .drive(Launch::Stopped, |conn| async move {
            until_the_image_check_after_a_build_waits(&conn, rig).await;
            for method in ["start_all", "build"] {
                let code = answered_within_a_second(method, conn.code(method, Value::Null)).await;
                assert_eq!(code, "busy", "{method}");
            }
            conn.ok("quit").await;
        })
        .await;
}

#[tokio::test(flavor = "current_thread")]
async fn quit_ends_the_agent_within_a_second_while_the_image_is_checked_after_a_build() {
    let rig = image_check_after_a_build_rig();
    let rig = &rig;
    let (ended, sent) = rig
        .drive(Launch::Stopped, |conn| async move {
            until_the_image_check_after_a_build_waits(&conn, rig).await;
            let sent = Instant::now();
            let answer = answered_within_a_second("quit", conn.call("quit", Value::Null))
                .await
                .unwrap();
            assert_eq!(answer["state"], "quitting");
            sent
        })
        .await;
    assert_eq!(ended.reason, QUIT);
    let ended_in = rig.ended_within(sent);
    assert!(
        ended_in < Duration::from_secs(1),
        "the agent ended {ended_in:?} after quit was sent"
    );
    assert!(rig.lock_is_free());
}

#[tokio::test(flavor = "current_thread")]
async fn stop_all_abandons_the_image_check_after_a_build_and_leaves_the_agent_stopped_by_you() {
    let rig = image_check_after_a_build_rig();
    let rig = &rig;
    let (_, ()) = rig
        .drive(Launch::Stopped, |conn| async move {
            until_the_image_check_after_a_build_waits(&conn, rig).await;
            let answer = answered_within_a_second("stop_all", conn.call("stop_all", Value::Null))
                .await
                .unwrap();
            assert_eq!(answer["state"], "stopped");
            let snapshot = conn.status().await;
            assert_eq!(snapshot.agent.state, "stopped");
            assert_eq!(snapshot.agent.reason.unwrap().code, "by_you");
            let build = snapshot.agent.build.unwrap();
            assert_eq!(build.outcome, "ready");
            assert!(build.finished.is_some());
            conn.ok("quit").await;
        })
        .await;
}

/// a rig whose build ends ready when a stop interrupts it, and whose image check would
/// wait for a permit that no test gives.
fn commit_after_a_stop_rig() -> Rig {
    let rig = image_check_after_a_build_rig();
    rig.builder.ok_after_stop.set(true);
    rig
}

#[tokio::test(flavor = "current_thread")]
async fn quit_ends_the_agent_within_a_second_when_a_build_commits_after_the_stop() {
    let rig = commit_after_a_stop_rig();
    let rig = &rig;
    let (ended, sent) = rig
        .drive(Launch::Stopped, |conn| async move {
            conn.ok("build").await;
            let sent = Instant::now();
            let answer = answered_within_a_second("quit", conn.call("quit", Value::Null))
                .await
                .unwrap();
            assert_eq!(answer["state"], "quitting");
            sent
        })
        .await;
    assert_eq!(ended.reason, QUIT);
    let ended_in = rig.ended_within(sent);
    assert!(
        ended_in < Duration::from_secs(1),
        "the agent ended {ended_in:?} after quit was sent"
    );
    assert!(rig.backend.state.borrow().image_checks.is_empty());
}

#[tokio::test(flavor = "current_thread")]
async fn stop_all_skips_the_image_check_when_a_build_commits_after_the_stop() {
    let rig = commit_after_a_stop_rig();
    let rig = &rig;
    let (_, ()) = rig
        .drive(Launch::Stopped, |conn| async move {
            conn.ok("build").await;
            let answer = answered_within_a_second("stop_all", conn.call("stop_all", Value::Null))
                .await
                .unwrap();
            assert_eq!(answer["state"], "stopped");
            let snapshot = conn.status().await;
            assert_eq!(snapshot.agent.state, "stopped");
            assert_eq!(snapshot.agent.reason.unwrap().code, "by_you");
            assert_eq!(snapshot.agent.build.unwrap().outcome, "ready");
            conn.ok("quit").await;
        })
        .await;
    assert!(rig.backend.state.borrow().image_checks.is_empty());
}

/// what a successful build leaves, whatever the agent was stopped for before it.
fn assert_stopped_by_you_with_a_ready_image(snapshot: &marshal_cli::agent::snapshot::Snapshot) {
    let reason = snapshot.agent.reason.as_ref().unwrap();
    assert_eq!(reason.code, "by_you", "{snapshot:#?}");
    assert_eq!(reason.message, "stopped by you");
    assert_eq!(snapshot.agent.build.as_ref().unwrap().outcome, "ready");
    assert!(
        snapshot.configuration.problems.is_empty(),
        "a problem of an earlier read remains: {snapshot:#?}"
    );
    assert_eq!(snapshot.pools.len(), 1, "{snapshot:#?}");
    assert_eq!(snapshot.images[0].name, "actions-runner:local");
}

#[tokio::test(flavor = "current_thread")]
async fn a_successful_build_after_a_missing_image_leaves_the_agent_stopped_by_you() {
    let rig = Rig::new(ONE_POOL);
    rig.backend
        .state
        .borrow_mut()
        .image_answers
        .push_back(marshal_cli::image::check::ImageCheck::Missing);
    let rig = &rig;
    let (_, ()) = rig
        .drive(Launch::Running, |conn| async move {
            let snapshot = conn.until_state("stopped").await;
            assert_eq!(snapshot.agent.reason.unwrap().code, "image_unusable");
            conn.ok("build").await;
            let snapshot = conn
                .until("the build to end", |s| {
                    s.agent.state == "stopped"
                        && s.agent.build.as_ref().is_some_and(|b| b.outcome == "ready")
                })
                .await;
            assert_stopped_by_you_with_a_ready_image(&snapshot);
            conn.ok("quit").await;
        })
        .await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_build_uses_the_configuration_in_use_and_does_not_read_the_file() {
    let rig = Rig::new(ONE_POOL);
    let rig = &rig;
    let (_, ()) = rig
        .drive(Launch::Stopped, |conn| async move {
            conn.until_state("stopped").await;
            rig.write_toml(&ONE_POOL_TOML.replace("actions-runner:local", "other:1"));
            conn.ok("build").await;
            let snapshot = conn
                .until("the build to end", |s| {
                    s.agent.state == "stopped"
                        && s.agent.build.as_ref().is_some_and(|b| b.outcome == "ready")
                })
                .await;
            assert_stopped_by_you_with_a_ready_image(&snapshot);
            conn.ok("quit").await;
        })
        .await;
    assert_eq!(*rig.builder.images.borrow(), ["actions-runner:local"]);
}

#[tokio::test(flavor = "current_thread")]
async fn a_successful_build_after_no_pool_could_start_leaves_the_agent_stopped_by_you() {
    // no token is stored, so no pool can start
    let rig = Rig::new(ONE_POOL);
    let rig = &rig;
    let (_, ()) = rig
        .drive(Launch::Running, |conn| async move {
            let snapshot = conn.until_state("stopped").await;
            assert_eq!(snapshot.agent.reason.unwrap().code, "no_pool_started");
            conn.ok("build").await;
            let snapshot = conn
                .until("the build to end", |s| {
                    s.agent.state == "stopped"
                        && s.agent.build.as_ref().is_some_and(|b| b.outcome == "ready")
                })
                .await;
            assert_stopped_by_you_with_a_ready_image(&snapshot);
            conn.ok("quit").await;
        })
        .await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_failed_build_stops_the_agent_with_its_reason() {
    let rig = Rig::new(ONE_POOL);
    rig.builder
        .results
        .borrow_mut()
        .push_back(Err("the step failed".to_string()));
    let rig = &rig;
    let (_, ()) = rig
        .drive(Launch::Stopped, |conn| async move {
            conn.ok("build").await;
            let snapshot = conn.until_state("stopped").await;
            let reason = snapshot.agent.reason.unwrap();
            assert_eq!(reason.code, "image_build_failed");
            assert!(reason.message.contains("the step failed"));
            assert_eq!(snapshot.agent.build.unwrap().outcome, "failed");
            conn.ok("quit").await;
        })
        .await;
}

#[tokio::test(flavor = "current_thread")]
async fn stop_all_cancels_a_build() {
    let rig = Rig::new(ONE_POOL);
    rig.builder.hold.set(true);
    let rig = &rig;
    let (_, ()) = rig
        .drive(Launch::Stopped, |conn| async move {
            conn.ok("build").await;
            let answer = conn.ok("stop_all").await;
            assert_eq!(answer["state"], "stopped");
            let snapshot = conn.status().await;
            assert_eq!(snapshot.agent.reason.unwrap().code, "by_you");
            assert_eq!(snapshot.agent.build.unwrap().outcome, "cancelled");
            conn.ok("quit").await;
        })
        .await;
    assert!(rig.builder.stopped.get());
}

#[tokio::test(flavor = "current_thread")]
async fn quit_cancels_a_build_and_ends_the_agent() {
    let rig = Rig::new(ONE_POOL);
    rig.builder.hold.set(true);
    let rig = &rig;
    let (ended, ()) = rig
        .drive(Launch::Stopped, |conn| async move {
            conn.ok("build").await;
            conn.ok("quit").await;
        })
        .await;
    assert_eq!(ended.reason, QUIT);
    assert!(rig.builder.stopped.get());
}

#[tokio::test(flavor = "current_thread")]
async fn an_axmc_configuration_without_an_image_name_builds_the_default_image() {
    let rig = Rig::new(ONE_POOL);
    rig.remove("config.json");
    rig.profile.set(marshal_cli::profile::Profile::Axmc);
    rig.write_toml(
        "schema_version = 1\nrouting_label = \"axmc\"\n\n[budget]\ncpus = 8\nmemory_gb = 16\n\
         disk_gb = 120\n\n[[pool]]\nname = \"r\"\nrepository = \"o/r\"\nrunners = 1\n\
         disk_gb = 40\n",
    );
    let rig = &rig;
    let (_, ()) = rig
        .drive(Launch::Stopped, |conn| async move {
            assert_eq!(conn.status().await.configuration.status, "valid");
            conn.ok("build").await;
            conn.until("the build to end", |s| {
                s.agent.build.as_ref().is_some_and(|b| b.outcome == "ready")
            })
            .await;
            conn.ok("quit").await;
        })
        .await;
    assert_eq!(*rig.builder.images.borrow(), ["actions-runner:local"]);
}

#[tokio::test(flavor = "current_thread")]
async fn build_is_refused_while_the_runners_run() {
    let rig = running_rig();
    let rig = &rig;
    let (_, ()) = rig
        .drive(Launch::Running, |conn| async move {
            conn.until_runner_runs().await;
            assert_eq!(conn.code("build", Value::Null).await, "refused");
            rig.mark_running();
            conn.ok("quit").await;
        })
        .await;
    assert!(rig.builder.images.borrow().is_empty());
}

#[tokio::test(flavor = "current_thread")]
async fn build_is_refused_without_a_configuration_in_use_until_a_start_reads_one() {
    let rig = Rig::new(ONE_POOL);
    rig.write_toml(&ONE_POOL_TOML.replace("runners = 1", "runners = 0"));
    let rig = &rig;
    let (_, ()) = rig
        .drive(Launch::Stopped, |conn| async move {
            assert_eq!(conn.code("build", Value::Null).await, "refused");
            // a valid file is not read by a build, only by a start
            rig.write_toml(ONE_POOL_TOML);
            assert_eq!(conn.code("build", Value::Null).await, "refused");
            // the refusals changed nothing
            let snapshot = conn.status().await;
            assert_eq!(snapshot.agent.state, "stopped");
            assert_eq!(snapshot.configuration.status, "invalid");
            conn.ok("quit").await;
        })
        .await;
    assert!(rig.builder.images.borrow().is_empty());
}

// the configuration file --------------------------------------------------------------

#[tokio::test(flavor = "current_thread")]
async fn the_first_start_migrates_config_json_and_reads_config_toml_from_then_on() {
    let rig = running_rig();
    let rig = &rig;
    let (_, ()) = rig
        .drive(Launch::Running, |conn| async move {
            let snapshot = conn.until_runner_runs().await;
            let configuration = &snapshot.configuration;
            assert!(configuration.path.ends_with("config.toml"));
            assert_eq!(configuration.status, "valid");
            assert_eq!(configuration.in_use.as_ref().unwrap().source, "file");
            let migration = configuration.migration.as_ref().unwrap();
            assert_eq!(migration.state, "migrated");
            assert!(migration.at.is_some());
            rig.mark_running();
            conn.ok("quit").await;
        })
        .await;
    let toml = std::fs::read_to_string(rig.root.path().join("config.toml")).unwrap();
    assert!(toml.starts_with("# Converted from config.json"), "{toml}");
    assert!(!toml.contains("token"), "{toml}");
    assert!(rig.root.path().join("config.json").exists());
    assert!(
        rig.log
            .lines()
            .join("\n")
            .contains("Migrated config.json to config.toml")
    );
}

#[tokio::test(flavor = "current_thread")]
async fn a_config_json_that_breaks_the_rules_is_not_migrated_and_names_its_problems() {
    let rig = Rig::new(&ONE_POOL.replace(r#""slots":1"#, r#""slots":0"#));
    let rig = &rig;
    let (_, ()) = rig
        .drive(Launch::Running, |conn| async move {
            let snapshot = conn.until_state("stopped").await;
            let reason = snapshot.agent.reason.unwrap();
            assert_eq!(reason.code, "invalid_configuration");
            assert!(
                reason.message.starts_with("config.json is not valid"),
                "{reason:?}"
            );
            assert!(
                snapshot.configuration.problems[0].starts_with("repositories[0].slots"),
                "{:?}",
                snapshot.configuration.problems
            );
            assert_eq!(snapshot.configuration.in_use, None);
            assert_eq!(snapshot.configuration.migration.unwrap().state, "failed");
            conn.ok("quit").await;
        })
        .await;
    assert!(!rig.root.path().join("config.toml").exists());
}

#[tokio::test(flavor = "current_thread")]
async fn a_start_with_a_bad_file_runs_the_last_valid_configuration_and_shows_the_problems() {
    let rig = running_rig();
    let rig = &rig;
    let (_, ()) = rig
        .drive(Launch::Running, |mut conn| async move {
            conn.until_runner_runs().await;
            rig.mark_running();
            conn.ok("stop_all").await;
            conn.client.subscribe().await.unwrap();
            rig.write_toml(&ONE_POOL_TOML.replace("runners = 1", "runners = 0"));
            assert_eq!(conn.ok("start_all").await["state"], "resuming");
            // a subscriber is told of the problems the start found
            let told = tokio::time::timeout(Duration::from_secs(5), async {
                loop {
                    if let marshal_cli::agent::Push::Event { snapshot, .. } = conn.push().await
                        && !snapshot.configuration.problems.is_empty()
                    {
                        return snapshot;
                    }
                }
            })
            .await
            .expect("the subscriber was not told");
            assert_eq!(told.configuration.status, "invalid");
            assert!(
                told.configuration.problems[0].contains("pool[0].runners"),
                "{:?}",
                told.configuration.problems
            );
            assert_eq!(told.configuration.in_use.unwrap().source, "last_valid");
            conn.until_runner_runs().await;

            // repaired, the next start uses the file and the problems clear
            rig.mark_running();
            conn.ok("stop_all").await;
            rig.write_toml(ONE_POOL_TOML);
            conn.ok("start_all").await;
            let snapshot = conn.until_runner_runs().await;
            assert!(snapshot.configuration.problems.is_empty());
            assert_eq!(snapshot.configuration.status, "valid");
            assert_eq!(snapshot.configuration.in_use.unwrap().source, "file");
            rig.mark_running();
            conn.ok("quit").await;
        })
        .await;
    assert!(rig.log.lines().join("\n").contains("stays in use"));
}

#[tokio::test(flavor = "current_thread")]
async fn a_deleted_config_toml_beside_config_json_is_a_migration_for_the_next_start() {
    let rig = running_rig();
    let rig = &rig;
    let (_, ()) = rig
        .drive(Launch::Running, |conn| async move {
            conn.until_runner_runs().await;
            rig.mark_running();
            conn.ok("stop_all").await;
            rig.remove("config.toml");
            conn.ok("start_all").await;
            let snapshot = conn.until_runner_runs().await;
            assert_eq!(snapshot.configuration.status, "missing");
            assert_eq!(snapshot.configuration.in_use.unwrap().source, "last_valid");
            assert_eq!(snapshot.configuration.migration.unwrap().state, "pending");
            rig.mark_running();
            conn.ok("quit").await;
        })
        .await;
    // only a start migrates
    assert!(!rig.root.path().join("config.toml").exists());
}

#[tokio::test(flavor = "current_thread")]
async fn without_a_configuration_in_use_a_pending_migration_says_to_launch_marshal_again() {
    // neither file exists at the start, and config.json appears after it
    let rig = Rig::new(ONE_POOL);
    rig.remove("config.json");
    let rig = &rig;
    let (_, ()) = rig
        .drive(Launch::Stopped, |conn| async move {
            rig.write_json(ONE_POOL);
            let answer = conn.ok("start_all").await;
            assert_eq!(answer["reason"]["code"], "no_configuration");
            assert!(
                answer["reason"]["message"]
                    .as_str()
                    .unwrap()
                    .contains("quit Marshal and launch it again"),
                "{answer}"
            );
            let snapshot = conn.status().await;
            assert_eq!(snapshot.configuration.migration.unwrap().state, "pending");
            conn.ok("quit").await;
        })
        .await;
}

// the runtime core's restarts ---------------------------------------------------------

/// the core fails each time a job container is run (a panic in the fake), so it is
/// restarted after 10, 30 and 60 s of the fake clock and, at the fourth failure within
/// the window, the agent stops. Each restart waits 400 ms of real time, so the script
/// can look at the window; no timer option of the agent is needed.
#[tokio::test(flavor = "current_thread")]
async fn a_failing_core_is_restarted_with_a_due_time_and_stops_at_the_limit() {
    let rig = running_rig();
    rig.clock.pause.set(Duration::from_millis(400));
    rig.backend.state.borrow_mut().on_run = Some(Box::new(|| panic!("the core broke")));
    let rig = &rig;
    let (_, ()) = rig
        .drive(Launch::Running, |conn| async move {
            let mut dues = Vec::new();
            for _ in 0..3 {
                let snapshot = conn
                    .until("a restart due", |s| {
                        s.agent.restart_due.is_some() && !dues.contains(&s.agent.restart_due)
                    })
                    .await;
                dues.push(snapshot.agent.restart_due);
                // the agent is still running, and its pool list is empty for the
                // window, so the totals over the listed pools read 0
                assert_eq!(snapshot.agent.state, "running", "{snapshot:#?}");
                assert!(snapshot.pools.is_empty(), "{snapshot:#?}");
                assert_eq!((snapshot.runners_up, snapshot.runners_wanted), (0, 0));
                assert_eq!(snapshot.repositories.len(), 1, "{snapshot:#?}");
            }
            let due: Vec<u64> = dues.into_iter().map(Option::unwrap).collect();
            // each due time is the failure's plus the delay, and a failure comes after
            // the previous due time
            assert!(due[1] >= due[0] + 30_000, "{due:?}");
            assert!(due[2] >= due[1] + 60_000, "{due:?}");

            let snapshot = conn.until_state("stopped").await;
            let reason = snapshot.agent.reason.as_ref().unwrap();
            assert_eq!(reason.code, "restart_limit");
            assert_eq!(snapshot.agent.restart_due, None);
            // a stopped agent lists its pools again
            assert_eq!(snapshot.pools.len(), 1, "{snapshot:#?}");
            conn.ok("quit").await;
        })
        .await;
    let lines = rig.log.lines().join("\n");
    for delay in ["10 s", "30 s", "60 s"] {
        assert!(
            lines.contains(&format!("Restarting the runtime core in {delay}.")),
            "{lines}"
        );
    }
    assert!(lines.contains("failed too often"), "{lines}");
}

// tokens ---------------------------------------------------------------------------

/// `token_set` and `token_remove` change the store, not the lifecycle, so they are
/// answered in the state the caller finds the agent in.
async fn assert_tokens_are_answered(conn: &support::agent::Conn, state: &str) {
    assert_eq!(conn.status().await.agent.state, state);
    conn.set_token("o/r", "fake-token-cccc-3333")
        .await
        .unwrap_or_else(|error| panic!("token_set while {state}: {error}"));
    assert!(conn.status().await.pools[0].has_token, "while {state}");
    conn.client
        .token_remove("o/r")
        .await
        .unwrap_or_else(|error| panic!("token_remove while {state}: {error}"));
    assert!(!conn.status().await.pools[0].has_token, "while {state}");
    assert_eq!(conn.status().await.agent.state, state, "the state changed");
}

#[tokio::test(flavor = "current_thread")]
async fn tokens_are_set_and_removed_while_the_agent_resumes() {
    for held in HELD {
        let rig = resuming_rig(held);
        let rig = &rig;
        let (_, ()) = rig
            .drive(Launch::Running, |conn| async move {
                conn.until_state("resuming").await;
                assert_tokens_are_answered(&conn, "resuming").await;
                conn.ok("quit").await;
            })
            .await;
    }
}

#[tokio::test(flavor = "current_thread")]
async fn tokens_are_set_and_removed_while_the_agent_builds() {
    let rig = Rig::new(ONE_POOL);
    rig.store_token("o", "r", TOKEN);
    rig.builder.hold.set(true);
    let rig = &rig;
    let (_, ()) = rig
        .drive(Launch::Stopped, |conn| async move {
            conn.ok("build").await;
            assert_tokens_are_answered(&conn, "building").await;
            conn.ok("quit").await;
        })
        .await;
}

#[tokio::test(flavor = "current_thread")]
async fn tokens_are_set_and_removed_while_the_agent_stops() {
    let rig = running_rig();
    rig.backend.state.borrow_mut().stop_hangs = true;
    rig.times.set(StopTimes {
        exit_deadline: Duration::from_secs(2),
        ..StopTimes::default()
    });
    let rig = &rig;
    let (_, ()) = rig
        .drive(Launch::Running, |conn| async move {
            conn.until_runner_runs().await;
            rig.mark_running();
            // the stop hangs until the exit deadline; a connection answers one request
            // at a time, so the calls are made on another
            let other = conn.another().await;
            let stop = async { conn.ok("stop_all").await };
            let meanwhile = async {
                other.until_state("stopping").await;
                assert_tokens_are_answered(&other, "stopping").await;
            };
            tokio::join!(stop, meanwhile);
            conn.ok("quit").await;
        })
        .await;
}

// pools ----------------------------------------------------------------------------

#[tokio::test(flavor = "current_thread")]
async fn a_pool_without_a_token_is_skipped_while_the_other_runs() {
    let rig = Rig::new(TWO_POOLS);
    rig.store_token("o", "r", TOKEN);
    rig.hold_jobs();
    let rig = &rig;
    let (_, ()) = rig
        .drive(Launch::Running, |conn| async move {
            conn.until_runner_runs().await;
            let snapshot = conn.status().await;
            let by_name = |name: &str| {
                snapshot
                    .pools
                    .iter()
                    .find(|pool| pool.name == name)
                    .unwrap()
            };
            assert_eq!(by_name("r").state, "running");
            assert_eq!(by_name("d").state, "skipped");
            assert!(!by_name("d").has_token);
            rig.mark_running();
            conn.ok("quit").await;
        })
        .await;
}
