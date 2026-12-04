//! the feed check's `--recorded` option, run as the release run runs it: a file that
//! `SHA256SUMS` cannot list because a job after the build made it is checked against the hash
//! that job handed over, and the option's refusals each have their own case. the feed and
//! the files are the fixtures' throwaway key's and signatures, as in `feed.rs`, except that
//! the installer and the archive hold different bytes, so that a hash used for the wrong
//! file is refused.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{SystemTime, UNIX_EPOCH};

use marshal_feed::{release_address, sha256_hex};

const MSI: &str = "marshal-1.4.0-windows-x64.msi";
const ARCHIVE: &str = "marshal-1.4.0-macos-arm64.app.tar.gz";

struct Sandbox(PathBuf);

impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// a directory holding a feed with a Windows and a Mac entry, the two files they name, the
/// throwaway public key, and a `SHA256SUMS` that lists the MSI and not the archive, as the
/// build's does. The two files hold different bytes, and each has its own signature.
struct Release {
    sandbox: Sandbox,
    msi_sha256: String,
    archive_sha256: String,
}

fn fixture(name: &str) -> Vec<u8> {
    std::fs::read(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures")
            .join(name),
    )
    .unwrap()
}

impl Release {
    fn new(name: &str) -> Self {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let directory = std::env::temp_dir().join(format!(
            "marshal-feed-recorded-{name}-{}-{nonce}",
            std::process::id()
        ));
        std::fs::create_dir_all(&directory).unwrap();
        let sandbox = Sandbox(directory);
        let msi = fixture("release-file.bin");
        let archive = fixture("recorded-archive.bin");
        let signature = |name: &str| String::from_utf8(fixture(name)).unwrap().trim().to_string();
        let (msi_sha256, archive_sha256) = (sha256_hex(&msi), sha256_hex(&archive));
        assert_ne!(
            msi_sha256, archive_sha256,
            "the two files must differ, or a hash used for the wrong file would pass"
        );
        std::fs::write(sandbox.0.join(MSI), &msi).unwrap();
        std::fs::write(sandbox.0.join(ARCHIVE), &archive).unwrap();
        std::fs::write(
            sandbox.0.join("SHA256SUMS"),
            format!("{msi_sha256}  {MSI}\n"),
        )
        .unwrap();
        std::fs::write(sandbox.0.join("key.pub"), fixture("recorded-key.pub")).unwrap();
        let feed = serde_json::json!({
            "version": "1.4.0",
            "platforms": {
                "windows-x86_64": {
                    "url": release_address("1.4.0", MSI),
                    "signature": signature("recorded-msi-1.4.0.sig"),
                },
                "darwin-aarch64": {
                    "url": release_address("1.4.0", ARCHIVE),
                    "signature": signature("recorded-archive-1.4.0.sig"),
                },
            }
        });
        std::fs::write(sandbox.0.join("latest.json"), feed.to_string()).unwrap();
        Self {
            sandbox,
            msi_sha256,
            archive_sha256,
        }
    }

    /// runs the feed check in the directory with `arguments`.
    fn check(&self, arguments: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_marshal-feed-check"))
            .args(arguments)
            .current_dir(&self.sandbox.0)
            .output()
            .unwrap()
    }

    /// the arguments of a check of both entries, with `--recorded` options in `options`
    /// placed after the key and before the feed.
    fn both(&self, options: &[&str]) -> Vec<String> {
        let mut arguments = vec!["--public-key".to_string(), "key.pub".to_string()];
        arguments.extend(options.iter().map(ToString::to_string));
        arguments.extend(
            [
                "latest.json",
                "1.4.0",
                "SHA256SUMS",
                &format!("windows-x86_64={MSI}"),
                &format!("darwin-aarch64={ARCHIVE}"),
            ]
            .map(String::from),
        );
        arguments
    }

    fn run(&self, arguments: &[String]) -> Output {
        let arguments: Vec<&str> = arguments.iter().map(String::as_str).collect();
        self.check(&arguments)
    }

    fn recorded(&self) -> String {
        format!("{ARCHIVE}={}", self.archive_sha256)
    }
}

fn accepted(output: &Output) -> String {
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    assert!(
        output.status.success(),
        "{stdout}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    stdout
}

fn refused(output: &Output, wording: &str) {
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{stderr}");
    assert!(stderr.contains(wording), "{stderr}");
}

#[test]
fn a_file_the_sums_cannot_list_is_checked_against_the_hash_handed_over() {
    let release = Release::new("accepts");
    let mut arguments = release.both(&[]);
    arguments.extend(["--recorded".to_string(), release.recorded()]);
    let stdout = accepted(&release.run(&arguments));
    assert!(stdout.contains(&format!("darwin-aarch64: {ARCHIVE} is signed for 1.4.0")));
    assert!(stdout.contains(&format!("windows-x86_64: {MSI} is signed for 1.4.0")));
}

#[test]
fn the_option_may_stand_anywhere_after_the_public_key() {
    let release = Release::new("anywhere");
    let recorded = release.recorded();
    // right after the key
    accepted(&release.run(&release.both(&["--recorded", &recorded])));
    // between the positional arguments
    let mut between = release.both(&[]);
    between.splice(5..5, ["--recorded".to_string(), recorded.clone()]);
    accepted(&release.run(&between));
    // after the last
    let mut last = release.both(&[]);
    last.extend(["--recorded".to_string(), recorded.clone()]);
    accepted(&release.run(&last));
    // without a key of its own, as the release run gives it, the first argument is the feed
    let output = release.check(&[
        "--recorded",
        &recorded,
        "latest.json",
        "1.4.0",
        "SHA256SUMS",
        &format!("windows-x86_64={MSI}"),
        &format!("darwin-aarch64={ARCHIVE}"),
    ]);
    // the committed release key does not verify the throwaway signature, which is the
    // refusal of the signature and not of the option
    refused(&output, "the signature does not verify");
    assert!(
        !String::from_utf8_lossy(&output.stderr).contains("--recorded"),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn the_public_key_stays_first() {
    let release = Release::new("first");
    let mut arguments = vec!["--recorded".to_string(), release.recorded()];
    arguments.extend(release.both(&[]));
    refused(&release.run(&arguments), "--public-key");
}

#[test]
fn a_file_without_a_listed_or_a_recorded_hash_is_refused() {
    let release = Release::new("unrecorded");
    refused(
        &release.run(&release.both(&[])),
        &format!("SHA256SUMS has no line for {ARCHIVE}"),
    );
}

#[test]
fn a_changed_file_is_refused_against_the_hash_handed_over() {
    let release = Release::new("changed");
    let other = "0".repeat(64);
    let mut arguments = release.both(&[]);
    arguments.extend(["--recorded".to_string(), format!("{ARCHIVE}={other}")]);
    let output = release.run(&arguments);
    refused(
        &output,
        &format!(
            "{ARCHIVE}'s SHA-256 is {}, and the recorded hash is {other}",
            release.archive_sha256
        ),
    );
    // the installer is checked against its line of SHA256SUMS, not the recorded hash
    assert!(
        !String::from_utf8_lossy(&output.stderr).contains(MSI),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn the_installer_is_held_to_its_line_of_the_sums_and_the_archive_to_the_hash_handed_over() {
    let release = Release::new("installer");
    // the sums list a hash that is neither file's for the installer, so the installer is
    // the file refused, with its own hash and the sums' line, which is not the recorded
    // hash, and the archive is accepted on its own
    let listed = "1".repeat(64);
    std::fs::write(
        release.sandbox.0.join("SHA256SUMS"),
        format!("{listed}  {MSI}\n"),
    )
    .unwrap();
    let mut arguments = release.both(&[]);
    arguments.extend(["--recorded".to_string(), release.recorded()]);
    let output = release.run(&arguments);
    refused(
        &output,
        &format!(
            "{MSI}'s SHA-256 is {}, and the recorded hash is {listed}",
            release.msi_sha256
        ),
    );
    assert!(
        !String::from_utf8_lossy(&output.stderr).contains(ARCHIVE),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn an_entry_that_is_not_a_name_and_64_lower_case_hex_digits_is_refused() {
    let release = Release::new("malformed");
    let upper = release.archive_sha256.to_uppercase();
    let short = &release.archive_sha256[..63];
    let long = format!("{}0", release.archive_sha256);
    let not_hex = format!("{}g", &release.archive_sha256[..63]);
    for entry in [
        ARCHIVE.to_string(),
        format!("{ARCHIVE}="),
        format!("{ARCHIVE}={upper}"),
        format!("{ARCHIVE}={short}"),
        format!("{ARCHIVE}={long}"),
        format!("{ARCHIVE}={not_hex}"),
        format!("={}", release.archive_sha256),
    ] {
        let mut arguments = release.both(&[]);
        arguments.extend(["--recorded".to_string(), entry.clone()]);
        let output = release.run(&arguments);
        refused(&output, &format!("'{entry}' is not <file>=<sha256>"));
    }
    // an option with nothing after it
    let mut arguments = release.both(&[]);
    arguments.push("--recorded".to_string());
    refused(
        &release.run(&arguments),
        "--recorded is not followed by <file>=<sha256>",
    );
}

#[test]
fn a_name_given_twice_is_refused() {
    let release = Release::new("twice");
    let mut arguments = release.both(&[]);
    for _ in 0..2 {
        arguments.extend(["--recorded".to_string(), release.recorded()]);
    }
    refused(
        &release.run(&arguments),
        &format!("--recorded names {ARCHIVE} twice"),
    );
}

#[test]
fn a_name_the_sums_also_list_is_refused() {
    let release = Release::new("listed");
    let mut arguments = release.both(&[]);
    arguments.extend([
        "--recorded".to_string(),
        format!("{MSI}={}", release.archive_sha256),
        "--recorded".to_string(),
        release.recorded(),
    ]);
    refused(
        &release.run(&arguments),
        &format!("--recorded names {MSI}, which SHA256SUMS lists too"),
    );
}

#[test]
fn an_entry_that_names_no_file_argument_is_refused() {
    let release = Release::new("unmatched");
    let mut arguments = release.both(&[]);
    arguments.extend([
        "--recorded".to_string(),
        release.recorded(),
        "--recorded".to_string(),
        format!(
            "marshal-1.4.0-macos-x64.app.tar.gz={}",
            release.archive_sha256
        ),
    ]);
    refused(
        &release.run(&arguments),
        "--recorded names marshal-1.4.0-macos-x64.app.tar.gz, which no <platform>=<file> argument names",
    );
}

#[test]
fn every_problem_is_listed() {
    let release = Release::new("every");
    let mut arguments = release.both(&[]);
    arguments.extend([
        "--recorded".to_string(),
        "not-an-entry".to_string(),
        "--recorded".to_string(),
        format!("{MSI}={}", release.archive_sha256),
        "--recorded".to_string(),
        format!("other.bin={}", release.archive_sha256),
    ]);
    let output = release.run(&arguments);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{stderr}");
    for wording in [
        "'not-an-entry' is not <file>=<sha256>",
        &format!("SHA256SUMS has no line for {ARCHIVE}"),
        &format!("--recorded names {MSI}, which SHA256SUMS lists too"),
        "--recorded names other.bin, which no <platform>=<file> argument names",
    ] {
        assert!(stderr.contains(wording), "{wording}\n{stderr}");
    }
}
