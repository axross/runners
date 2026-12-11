//! Configuration review and token saving through a session connected to a scratch agent.

use std::ffi::OsString;
use std::sync::Arc;
use std::time::Duration;

use marshal_cli::agent::config::ConfigRead;
use marshal_cli::agent::{AgentOptions, Launch};
use marshal_cli::token_store::{MemoryTokenStore, TokenKey, TokenStore};
use marshal_session::{ConfigAnswer, ConfigRequest, Handle};
use serde_json::json;

use crate::support::{FAKE_DOCKER, NoLauncher, ONE_POOL, Scratch, Screens, run_session};

const REJECTED: &str = "not-a-real-rejected-token-012345";
const TOKEN: &str = "not-a-real-token-0123456789";

async fn read_config(handle: &Handle) -> ConfigRead {
    let ConfigAnswer::Read(file) = handle.config(ConfigRequest::Read).await.unwrap() else {
        panic!("expected a configuration file");
    };
    file
}

async fn change_routing_label(handle: &Handle) {
    let file = read_config(handle).await;
    assert_eq!(file.status, "valid");
    let label = "scratch-runners";
    let edit = |check| ConfigRequest::Edit {
        revision: file.revision.clone(),
        edits: json!([{"op": "set", "path": "routing_label", "value": label}]),
        check,
    };
    let ConfigAnswer::Change(preview) = handle.config(edit(true)).await.unwrap() else {
        panic!("expected a preview");
    };
    assert_eq!(read_config(handle).await, file);
    let ConfigAnswer::Change(applied) = handle.config(edit(false)).await.unwrap() else {
        panic!("expected an applied edit");
    };
    assert_eq!(applied, preview);
    let saved = read_config(handle).await;
    assert_eq!(saved.settings["routing_label"], label);
    assert_eq!(saved.revision, applied.revision);
}

async fn wait_for_status(screens: &Screens, repository: &str, message: &str) {
    screens
        .until(message, Duration::from_secs(10), |shown| {
            shown
                .view
                .list()
                .and_then(|list| {
                    list.tokens
                        .rows
                        .iter()
                        .find(|row| row.repository == repository)
                })
                .and_then(|row| row.status.as_deref())
                .is_some_and(|status| status.starts_with(message))
        })
        .await;
}

#[tokio::test(flavor = "current_thread")]
async fn a_real_pool_accepts_a_reviewed_edit_and_reports_token_results_without_exposing_values() {
    let scratch = Scratch::new();
    scratch.write_config(ONE_POOL);
    let store = Arc::new(MemoryTokenStore::default());
    let agent = {
        let store = Arc::clone(&store);
        let root = scratch.path().to_path_buf();
        let engine = scratch.docker().into_os_string();
        std::thread::spawn(move || {
            let mut options = AgentOptions::new(Launch::Stopped);
            options.test_root = Some(&root);
            options.docker = Some(std::ffi::OsStr::new(FAKE_DOCKER));
            options.docker_environment = vec![(OsString::from("FAKE_DOCKER_DIR"), engine)];
            options.store = Some(store);
            let mut log = Vec::new();
            let code = marshal_cli::agent::run(options, &mut log);
            (code, log)
        })
    };

    crate::support::wait_for_agent(&scratch).await;
    let running = run_session(scratch.roots(), Arc::new(NoLauncher));
    let shown = running
        .screens
        .until("the list of pools", Duration::from_secs(30), |shown| {
            shown.view.list().is_some_and(|list| !list.pools.is_empty())
        })
        .await;

    let repository = &shown.view.list().unwrap().pools[0].repository;
    assert_eq!(repository, "o/r");
    change_routing_label(&running.handle).await;

    store.fail_with(Some("test store unavailable"));
    running
        .handle
        .set_token(repository.clone(), REJECTED.into())
        .await
        .unwrap();
    wait_for_status(&running.screens, repository, "Not saved:").await;
    store.fail_with(None);
    assert!(store.get(&TokenKey::of("o", "r")).unwrap().is_none());

    running
        .handle
        .set_token(repository.clone(), format!("  {TOKEN}\n"))
        .await
        .expect("the agent stored the token");

    let stored = store
        .get(&TokenKey::of("o", "r"))
        .unwrap()
        .expect("the token reached the store");
    assert_eq!(
        stored.expose(),
        TOKEN,
        "the token is trimmed, and nothing else"
    );

    wait_for_status(&running.screens, repository, "Token for o/r saved.").await;

    running.handle.quit();
    // the session ends first: joining the agent's thread blocks this runtime's only thread
    tokio::time::timeout(Duration::from_secs(60), running.ended)
        .await
        .expect("the app ended")
        .unwrap();
    let (code, agent_log) = agent.join().unwrap();
    assert_eq!(code, 0);

    let seen = serde_json::to_string(&running.screens.all()).unwrap();
    let agent_log = String::from_utf8_lossy(&agent_log);
    let session_log = running.log.text();
    for secret in [TOKEN, REJECTED] {
        assert!(!seen.contains(secret), "a view holds the token");
        assert!(
            !session_log.contains(secret),
            "the session log holds the token"
        );
        assert!(!agent_log.contains(secret), "the agent log holds the token");
    }
}
