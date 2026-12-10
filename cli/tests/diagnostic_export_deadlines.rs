//! the diagnostic export's deadlines: a copy, a removal and an exporter that never
//! end, against the fake `docker` and a real sink.
//!
//! These tests are a binary of their own, apart from `diagnostic_export`. On macOS a
//! child started by one test thread can inherit a pipe that another test thread has
//! just made for its own child, and these tests keep children alive for 18 s or
//! more, so a test that reads a pipe to its end could wait on one of them.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod support;

use std::time::Duration;

use marshal_cli::runtime::backend::{Backend, ExportOutcome};
use support::TempDir;
use support::diagnostic::{
    NAME, bundles, call_number, fake_holds_ended_diagnostic_containers, finalize, private_sink,
    record,
};
use support::docker::{FAKE_DOCKER, Fake};
use support::tart::ended_within;
use tokio::time::Instant;

/// a copy that never ends: the export ends at 18 s, its client with it, and the
/// removal follows at once.
#[tokio::test(flavor = "current_thread")]
async fn a_stalled_copy_ends_the_export_by_18_seconds_and_its_client_with_it() {
    let fake = Fake::exporting();
    let scratch = TempDir::new();
    let sink = private_sink(&scratch);
    fake.script("cp_mode", "hang");
    fake_holds_ended_diagnostic_containers(&fake, &[NAME]);
    let started = Instant::now();
    let finalized = finalize(&fake, &record(&sink, false), NAME).await;
    let took = started.elapsed();
    assert_eq!(finalized.export, ExportOutcome::Failed);
    assert!(finalized.removed);
    assert!(
        took >= Duration::from_secs(18) && took < Duration::from_millis(19_500),
        "{took:?}"
    );
    assert!(
        ended_within(
            fake.dir.path(),
            call_number(&fake, "cp"),
            Duration::from_secs(2),
        ),
        "the copy client outlived its export"
    );
    let bundle = &bundles(&sink)[0];
    assert!(!support::files(bundle).contains(&"complete.txt".to_string()));
}

/// a copy and a removal that never end: the finalisation ends by 24 s, and every
/// client it started has ended.
#[tokio::test(flavor = "current_thread")]
async fn a_stalled_copy_and_removal_end_the_finalisation_by_24_seconds() {
    let fake = Fake::exporting();
    let scratch = TempDir::new();
    let sink = private_sink(&scratch);
    fake.script("cp_mode", "hang");
    fake.script("rm_hangs", "");
    fake_holds_ended_diagnostic_containers(&fake, &[NAME]);
    let started = Instant::now();
    let finalized = finalize(&fake, &record(&sink, false), NAME).await;
    let took = started.elapsed();
    assert_eq!(finalized.export, ExportOutcome::Failed);
    assert!(!finalized.removed);
    assert!(
        took >= Duration::from_secs(24) && took < Duration::from_millis(25_500),
        "{took:?}"
    );
    assert!(fake.backend.retained().contains(NAME));
    for command in ["cp", "rm"] {
        assert!(
            ended_within(
                fake.dir.path(),
                call_number(&fake, command),
                Duration::from_secs(2),
            ),
            "docker {command} outlived its budget"
        );
    }
}

/// an exporter that ignores its liveness pipe: the pipe closes at 18 s, the child
/// is killed a second later, and its end is seen through the lock it held.
#[tokio::test(flavor = "current_thread")]
async fn an_exporter_that_overruns_is_killed_a_second_after_its_pipe_closes() {
    let fake = Fake::exporting_with(FAKE_DOCKER);
    let scratch = TempDir::new();
    let sink = private_sink(&scratch);
    fake_holds_ended_diagnostic_containers(&fake, &[NAME]);
    let started = Instant::now();
    let finalized = finalize(&fake, &record(&sink, false), NAME).await;
    let took = started.elapsed();
    assert_eq!(finalized.export, ExportOutcome::Failed);
    assert!(finalized.removed);
    assert!(
        took >= Duration::from_secs(19) && took < Duration::from_millis(20_500),
        "{took:?}"
    );
    let exporter = call_number(&fake, "export");
    assert!(
        ended_within(fake.dir.path(), exporter, Duration::from_millis(100)),
        "the exporter outlived its kill"
    );
    let call = &fake.invocations()[exporter];
    assert!(
        call.arguments
            .windows(2)
            .any(|pair| pair == ["--container", NAME])
    );
    #[cfg(unix)]
    assert_eq!(
        call.pgid,
        Some(call.pid),
        "the exporter has a group of its own"
    );
}
