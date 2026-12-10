//! what the diagnostic export tests share: finalising a container into a private sink
//! through the container backend, and reading the result.
#![allow(
    dead_code,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::fs;
use std::path::{Path, PathBuf};

use marshal_cli::runtime::backend::{Backend, Deadlines, DiagnosticRecord, Finalized};
use marshal_cli::runtime::diagnostic;
use tokio::time::Instant;

use super::TempDir;
use super::docker::Fake;

pub const NAME: &str = "d-1-20240305060708009";
pub const LABEL: &str = "runners.diagnostic-lifecycle=1";

pub fn fake_holds_ended_diagnostic_containers(fake: &Fake, names: &[&str]) {
    let lines: Vec<String> = names
        .iter()
        .map(|name| format!("{name}\t{LABEL}\texited"))
        .collect();
    fake.script("containers", &lines.join("\n"));
}

/// a sink private to the user and named without links, as the checks require.
pub fn private_sink(scratch: &TempDir) -> PathBuf {
    let sink = scratch.path().join("sink");
    fs::create_dir(&sink).unwrap();
    set_mode(&sink, 0o700);
    fs::canonicalize(sink).unwrap()
}

#[cfg(unix)]
pub fn set_mode(path: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

#[cfg(not(unix))]
pub fn set_mode(_path: &Path, _mode: u32) {}

pub fn record(sink: &Path, raw_records: bool) -> DiagnosticRecord {
    DiagnosticRecord {
        pool: "d".to_string(),
        directory: sink.to_str().unwrap().to_string(),
        raw_records,
    }
}

/// finalises `name` on a clock that starts now, as the job end does.
pub async fn finalize(fake: &Fake, record: &DiagnosticRecord, name: &str) -> Finalized {
    let retained = fake.backend.retained();
    if !retained.contains(name) {
        retained.adopt(name, record);
    }
    let claim = retained.claim(name).unwrap();
    diagnostic::finalize(&fake.backend, &claim, Deadlines::from(Instant::now())).await
}

/// the pool's bundles in the sink, sorted.
pub fn bundles(sink: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = fs::read_dir(sink)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| {
            path.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("d-bundle-")
        })
        .collect();
    found.sort();
    found
}

/// the number of the first call of `command` the fake `docker` received.
pub fn call_number(fake: &Fake, command: &str) -> usize {
    fake.invocations()
        .iter()
        .position(|call| call.arguments.first().map(String::as_str) == Some(command))
        .unwrap_or_else(|| panic!("docker {command} was never run"))
}
