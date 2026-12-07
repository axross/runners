//! the app against a real agent, real processes and real channels in a scratch host: the
//! native jobs exercise each shell build. A debug build only,
//! as the overrides that move the agent to a scratch host are.
#![cfg(debug_assertions)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod agent;
mod channel;
mod exporter;
mod squatter;
mod support;
mod token;

#[cfg(unix)]
#[tokio::test]
async fn the_app_dispatches_both_unix_shims_without_opening_the_shell() {
    use std::time::Duration;

    for mode in ["shim", "vm-shim"] {
        let child = tokio::process::Command::new(support::APP)
            .arg(mode)
            .env_remove("DISPLAY")
            .env_remove("WAYLAND_DISPLAY")
            .kill_on_drop(true)
            .output();
        let output = tokio::time::timeout(Duration::from_secs(10), child)
            .await
            .expect("the shim returned without starting the shell")
            .unwrap();
        assert_eq!(output.status.code(), Some(2), "{mode}: {output:?}");
    }
}
