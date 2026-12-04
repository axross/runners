//! the update drain on Tart runners, with the resident agent on the axmc profile as a
//! real process against the fake `tart`, the fake `softnet`, the fake `docker` in the
//! VMs and a loopback GitHub stub. The runner in the VM prints recorded lines, the
//! two a real runner writes, so the Tart backend reads the job activity the drain
//! acts on: an idle runner's VM is stopped and deleted, a busy one's is waited for,
//! and nothing registers in between. The drain's 6-hour bound cannot run in real time
//! here; `tart_slot.rs` checks the stop at the bound on the same backend.
#![cfg(unix)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod support;

use std::time::Duration;

use marshal_cli::agent::Push;
use marshal_cli::agent::machine::UPDATE;
use marshal_cli::agent::wire::UpdateEnding;
use serde_json::json;

use support::agent::{AgentProcess, Conn};
use support::axmc::{MacHost, github, linux};
use support::stub::Stub;

/// the lines the runner in the VM prints, each on the stream it names.
const LISTENING: &str = "stdout\t2026-11-12 08:00:01Z: Listening for Jobs";
const RUNNING_JOB: &str = "stderr\t2026-11-12 08:03:00Z: Running job: build";

/// a host whose one Linux runner holds its container and prints `lines`.
fn host_whose_runner_says(lines: &str) -> MacHost {
    let host = MacHost::new(&[linux("linuxone", 1)]);
    host.docker_script("run_mode", "hold");
    host.docker_script("run_says", lines);
    host
}

fn only_the_golden_vm_is_left(host: &MacHost) -> bool {
    host.vm_names().len() == 1 && host.containers().is_empty()
}

/// the name of the one job container the fake engine holds, once it holds it.
async fn the_container(host: &MacHost) -> String {
    for _ in 0..1000 {
        if let Some(name) = host.containers().into_iter().next() {
            return name;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    panic!("the fake engine never held a job container");
}

/// the `ending` the agent pushes, skipping every other push.
async fn ending(conn: &mut Conn) -> (String, Option<UpdateEnding>) {
    loop {
        if let Push::Ending { reason, update, .. } = conn.push().await {
            return (reason, update);
        }
    }
}

/// whether no `ending` comes within `wait`.
async fn no_ending_within(conn: &mut Conn, wait: Duration) -> bool {
    let quiet = async {
        loop {
            if let Push::Ending { .. } = conn.push().await {
                return;
            }
        }
    };
    tokio::time::timeout(wait, quiet).await.is_err()
}

/// starts the agent, waits for its runner to run, and asks it to drain for 1.4.0.
async fn draining(host: &MacHost, stub: &Stub) -> (AgentProcess, Conn) {
    let agent = host.agent(&stub.address, &["linuxone"]);
    let conn = Conn::open(&agent.roots).await;
    conn.until_runner_runs().await;
    conn.call("drain_for_update", json!({ "version": "1.4.0" }))
        .await
        .unwrap();
    (agent, conn)
}

#[tokio::test(flavor = "current_thread")]
async fn an_idle_tart_runners_vm_is_stopped_and_deleted_and_nothing_registers() {
    let host = host_whose_runner_says(LISTENING);
    let stub = github();
    let (agent, mut conn) = draining(&host, &stub).await;
    let (reason, update) = ending(&mut conn).await;
    assert_eq!(reason, UPDATE);
    assert_eq!(update, Some(UpdateEnding::new("1.4.0", false)));
    let (exit, stderr) = agent.finish(Duration::from_secs(30)).await;
    assert_eq!(exit, Some(0), "{stderr}");
    assert!(only_the_golden_vm_is_left(&host), "{:?}", host.vm_names());
    assert_eq!(
        stub.requests().len(),
        1,
        "a registration during the drain: {:?}",
        host.tart_subcommands()
    );
    assert_eq!(host.count_of("clone"), 1, "a VM prepared during the drain");
}

#[tokio::test(flavor = "current_thread")]
async fn a_busy_tart_runners_vm_is_waited_for_until_its_guest_exits() {
    let host = host_whose_runner_says(&format!("{LISTENING}\n{RUNNING_JOB}"));
    let stub = github();
    let (agent, mut conn) = draining(&host, &stub).await;
    let container = the_container(&host).await;

    // several of the drain's looks at the marks, with the job still running
    assert!(no_ending_within(&mut conn, Duration::from_secs(2)).await);
    assert_eq!(
        host.containers(),
        std::slice::from_ref(&container),
        "the job was ended"
    );
    assert_eq!(host.vm_names().len(), 2, "the busy job's VM went");
    assert!(
        !host
            .tart_calls()
            .iter()
            .any(|call| call.iter().any(|word| word == "stop" || word == "kill")),
        "a busy runner was stopped: {:?}",
        host.tart_calls()
    );

    // the job ends in the guest
    host.end_job(&container);
    let (reason, update) = ending(&mut conn).await;
    assert_eq!(reason, UPDATE);
    assert_eq!(update, Some(UpdateEnding::new("1.4.0", false)));
    let (exit, stderr) = agent.finish(Duration::from_secs(30)).await;
    assert_eq!(exit, Some(0), "{stderr}");
    assert!(only_the_golden_vm_is_left(&host), "{:?}", host.vm_names());
    assert_eq!(stub.requests().len(), 1, "a registration during the drain");
    assert_eq!(host.count_of("clone"), 1, "a VM prepared during the drain");
}

#[tokio::test(flavor = "current_thread")]
async fn a_tart_runner_that_printed_neither_line_is_waited_for() {
    let host = host_whose_runner_says("");
    let stub = github();
    let (agent, mut conn) = draining(&host, &stub).await;
    let container = the_container(&host).await;
    assert!(no_ending_within(&mut conn, Duration::from_secs(2)).await);
    assert_eq!(
        host.containers(),
        std::slice::from_ref(&container),
        "the job was ended"
    );
    host.end_job(&container);
    assert_eq!(ending(&mut conn).await.0, UPDATE);
    let (exit, stderr) = agent.finish(Duration::from_secs(30)).await;
    assert_eq!(exit, Some(0), "{stderr}");
}
