//! the rules the app takes a release by, and the release run's feed check, against
//! throwaway keys and signatures (see `fixtures/README.md`).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use marshal_feed::{
    Refusal, Released, check_feed, download_allowed, newer, recorded_sha256, release_address,
    sha256_hex, verify,
};
use url::Url;

fn fixture(name: &str) -> String {
    let path = format!("{}/tests/fixtures/{name}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(path)
        .expect("a fixture")
        .trim()
        .to_string()
}

fn release_file() -> Vec<u8> {
    let path = format!(
        "{}/tests/fixtures/release-file.bin",
        env!("CARGO_MANIFEST_DIR")
    );
    std::fs::read(path).expect("the release file")
}

const MSI: &str = "marshal-1.4.0-windows-x64.msi";

#[test]
fn a_signature_made_for_the_version_verifies() {
    let bytes = release_file();
    assert_eq!(
        verify(
            &bytes,
            &fixture("signed-1.4.0.sig"),
            &fixture("key.pub"),
            "1.4.0"
        ),
        Ok(())
    );
    // the plugin compares the signed version as semver, so a leading v matches
    assert_eq!(
        verify(
            &bytes,
            &fixture("signed-1.4.0.sig"),
            &fixture("key.pub"),
            "v1.4.0"
        ),
        Ok(())
    );
}

#[test]
fn a_changed_file_or_another_key_does_not_verify() {
    let mut changed = release_file();
    if let Some(byte) = changed.last_mut() {
        *byte ^= 1;
    }
    assert!(matches!(
        verify(
            &changed,
            &fixture("signed-1.4.0.sig"),
            &fixture("key.pub"),
            "1.4.0"
        ),
        Err(Refusal::Signature(_))
    ));
    assert!(matches!(
        verify(
            &release_file(),
            &fixture("signed-1.4.0.sig"),
            &fixture("other-key.pub"),
            "1.4.0"
        ),
        Err(Refusal::Signature(_))
    ));
    // an empty key, as a configuration with no committed key holds
    assert!(matches!(
        verify(&release_file(), &fixture("signed-1.4.0.sig"), "", "1.4.0"),
        Err(Refusal::Signature(_))
    ));
    // the committed key reads as a minisign key, so a throwaway key's signature fails
    // on the key, not on reading it
    let committed = marshal_feed::committed_public_key().unwrap();
    match verify(
        &release_file(),
        &fixture("signed-1.4.0.sig"),
        &committed,
        "1.4.0",
    ) {
        Err(Refusal::Signature(why)) => assert!(!why.starts_with("the public key"), "{why}"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn whitespace_around_the_key_or_signature_is_refused_as_the_plugin_refuses_it() {
    let bytes = release_file();
    let key = fixture("key.pub");
    let signature = fixture("signed-1.4.0.sig");
    assert!(matches!(
        verify(&bytes, &signature, &format!("{key}\n"), "1.4.0"),
        Err(Refusal::Signature(_))
    ));
    assert!(matches!(
        verify(&bytes, &format!(" {signature}"), &key, "1.4.0"),
        Err(Refusal::Signature(_))
    ));
}

#[test]
fn the_signature_must_name_the_feeds_version() {
    let bytes = release_file();
    // a validly signed older release offered under a newer version number
    assert_eq!(
        verify(
            &bytes,
            &fixture("signed-1.3.0.sig"),
            &fixture("key.pub"),
            "1.4.0"
        ),
        Err(Refusal::SignedVersion {
            signed: Some("1.3.0".into()),
            announced: "1.4.0".into()
        })
    );
    assert_eq!(
        verify(
            &bytes,
            &fixture("unversioned.sig"),
            &fixture("key.pub"),
            "1.4.0"
        ),
        Err(Refusal::SignedVersion {
            signed: None,
            announced: "1.4.0".into()
        })
    );
}

#[test]
fn only_this_repositorys_release_files_are_downloaded() {
    let allowed = |address: &str| download_allowed(&Url::parse(address).expect("an address"));
    assert_eq!(
        allowed("https://github.com/axross/runners/releases/download/v1.4.0/marshal.msi"),
        Ok(())
    );
    for refused in [
        "http://github.com/axross/runners/releases/download/v1.4.0/marshal.msi",
        "https://github.com.example.invalid/axross/runners/releases/download/v1.4.0/m.msi",
        "https://objects.githubusercontent.com/axross/runners/releases/download/v1/m.msi",
        "https://github.com:8443/axross/runners/releases/download/v1.4.0/marshal.msi",
        "https://someone@github.com/axross/runners/releases/download/v1.4.0/marshal.msi",
        "https://github.com/axross/runners-fork/releases/download/v1.4.0/marshal.msi",
        "https://github.com/axross/runners/releases/downloads/v1.4.0/marshal.msi",
        "https://github.com/axross/runners/archive/refs/tags/v1.4.0.zip",
        // dot segments are resolved before the path is read
        "https://github.com/axross/runners/releases/download/../../../other/r/m.msi",
    ] {
        assert!(
            matches!(allowed(refused), Err(Refusal::Address(_))),
            "{refused} was allowed"
        );
    }
}

#[test]
fn only_a_newer_version_is_an_update() {
    assert_eq!(newer("1.3.9", "1.4.0"), Ok(true));
    assert_eq!(newer("1.4.0", "1.4.0"), Ok(false));
    assert_eq!(newer("1.10.0", "1.9.0"), Ok(false));
    assert_eq!(newer("0.0.0-dev", "0.0.0"), Ok(true));
    assert!(matches!(newer("1.4", "1.5.0"), Err(Refusal::Version(_))));
}

fn feed(version: &str, url: &str, signature: &str) -> String {
    serde_json::json!({
        "version": version,
        "pub_date": "2026-12-01T18:00:00Z",
        "platforms": { "windows-x86_64": { "url": url, "signature": signature } }
    })
    .to_string()
}

fn checked(feed: &str, version: &str, recorded: &str, key: &str) -> Result<(), Vec<Refusal>> {
    let bytes = release_file();
    check_feed(
        feed,
        version,
        &[Released {
            platform: "windows-x86_64",
            name: MSI,
            bytes: &bytes,
            recorded_sha256: recorded,
        }],
        &fixture(key),
    )
}

#[test]
fn the_feed_check_passes_the_feed_the_release_run_writes() {
    let sha = sha256_hex(&release_file());
    let good = feed(
        "1.4.0",
        &release_address("1.4.0", MSI),
        &fixture("signed-1.4.0.sig"),
    );
    assert_eq!(checked(&good, "1.4.0", &sha, "key.pub"), Ok(()));
    assert_eq!(
        release_address("1.4.0", MSI),
        "https://github.com/axross/runners/releases/download/v1.4.0/marshal-1.4.0-windows-x64.msi"
    );
}

#[test]
fn the_feed_check_lists_every_problem() {
    let sha = sha256_hex(&release_file());
    let wrong = feed(
        "1.3.0",
        &release_address("1.3.0", MSI),
        &fixture("signed-1.3.0.sig"),
    );
    let refusals = checked(&wrong, "1.4.0", &"0".repeat(64), "key.pub").expect_err("refused");
    let text: Vec<String> = refusals.iter().map(ToString::to_string).collect();
    assert_eq!(refusals.len(), 4, "{text:#?}");
    assert!(
        text.iter()
            .any(|line| line.contains("names version 1.3.0, and the release is 1.4.0"))
    );
    assert!(
        text.iter()
            .any(|line| line.contains("/v1.3.0/") && line.contains("not https"))
    );
    assert!(
        text.iter()
            .any(|line| line.contains("the recorded hash is 0000"))
    );
    assert!(refusals.contains(&Refusal::SignedVersion {
        signed: Some("1.3.0".into()),
        announced: "1.4.0".into()
    }));

    let good = feed(
        "1.4.0",
        &release_address("1.4.0", MSI),
        &fixture("signed-1.4.0.sig"),
    );
    let refusals = checked(&good, "1.4.0", &sha, "other-key.pub").expect_err("refused");
    assert!(matches!(refusals.as_slice(), [Refusal::Signature(_)]));
}

#[test]
fn the_feed_check_wants_exactly_the_signed_platforms() {
    let sha = sha256_hex(&release_file());
    let entry = serde_json::json!({
        "url": release_address("1.4.0", MSI),
        "signature": fixture("signed-1.4.0.sig"),
    });
    let extra = serde_json::json!({
        "version": "1.4.0",
        "platforms": { "windows-x86_64": entry.clone(), "darwin-aarch64": entry }
    })
    .to_string();
    let refusals = checked(&extra, "1.4.0", &sha, "key.pub").expect_err("refused");
    assert_eq!(refusals.len(), 1);
    assert!(refusals[0].to_string().contains("darwin-aarch64"));

    let none = serde_json::json!({ "version": "1.4.0", "platforms": {} }).to_string();
    let refusals = checked(&none, "1.4.0", &sha, "key.pub").expect_err("refused");
    assert_eq!(
        refusals,
        vec![Refusal::Feed(
            "the feed has no entry for windows-x86_64".into()
        )]
    );
    assert!(checked("{}", "1.4.0", &sha, "key.pub").is_err());
}

#[test]
fn a_recorded_sum_is_found_in_either_form() {
    let sums = format!("{} *a.msi\n{}  {MSI}\n", "a".repeat(64), "b".repeat(64));
    assert_eq!(recorded_sha256(&sums, MSI), Some("b".repeat(64).as_str()));
    assert_eq!(
        recorded_sha256(&sums, "a.msi"),
        Some("a".repeat(64).as_str())
    );
    assert_eq!(recorded_sha256(&sums, "c.msi"), None);
}

/// the names of the app crate's Tauri configuration files, `tauri.conf.json` and its
/// platform files such as `tauri.macos.conf.json`, sorted.
fn tauri_configuration_files() -> Vec<String> {
    let folder = format!("{}/../app", env!("CARGO_MANIFEST_DIR"));
    let mut names: Vec<String> = std::fs::read_dir(folder)
        .expect("the app crate's folder")
        .map(|entry| {
            entry
                .expect("an entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .filter(|name| name.starts_with("tauri") && name.ends_with(".conf.json"))
        .collect();
    names.sort();
    names
}

/// the app's configuration file, relative to the app crate.
fn app_json(relative: &str) -> serde_json::Value {
    let path = format!("{}/../app/{relative}", env!("CARGO_MANIFEST_DIR"));
    serde_json::from_str(&std::fs::read_to_string(path).expect("the file")).expect("JSON")
}

#[test]
fn the_updater_is_configured_as_the_plan_says_with_no_dangerous_option() {
    let configuration = app_json("tauri.conf.json");
    let updater = &configuration["plugins"]["updater"];
    let keys: Vec<&str> = updater
        .as_object()
        .expect("an updater configuration")
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(
        keys,
        ["endpoints", "pubkey", "requireSignedVersion", "windows"],
        "no dangerous option, no downgrades, no other key"
    );
    assert_eq!(
        updater["endpoints"],
        serde_json::json!([marshal_feed::ENDPOINT])
    );
    assert_eq!(updater["requireSignedVersion"], true);
    assert_eq!(
        updater["windows"],
        serde_json::json!({ "installMode": "passive" })
    );
    assert_eq!(
        marshal_feed::committed_public_key().ok().as_deref(),
        updater["pubkey"].as_str()
    );
    // the maintainer's update-feed key, minisign key ID 6F39E3131E21E1E4; a replaced key
    // strands every installed copy
    assert_eq!(
        updater["pubkey"],
        "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDZGMzlFMzEzMUUyMUUxRTQKUldUazRTRWVFK001Yjl3MllpMWlKbzhpUGsyRTd3YW1NY04xTEl4RStZVDlYN25nMEtPbUhhZ3UK"
    );
    let plugins: Vec<&String> = configuration["plugins"]
        .as_object()
        .expect("plugins")
        .keys()
        .collect();
    assert_eq!(plugins, ["updater"]);
}

#[test]
fn no_tauri_configuration_file_turns_a_cargo_feature_on() {
    // Tauri merges in the file of whichever platform it builds for, so every
    // `tauri*.conf.json` of the app crate is read, not a fixed pair
    let files = tauri_configuration_files();
    assert!(
        files.contains(&"tauri.conf.json".to_string()),
        "the shared file is not among {files:?}"
    );
    for file in files {
        assert!(
            app_json(&file)["build"]["features"].is_null(),
            "{file} sets build.features, which turns the rehearsal build on without a flag"
        );
    }
}

#[test]
fn the_macos_configuration_changes_no_plugin_and_no_build_setting() {
    // Tauri merges this file over the shared one in the macOS build, so a `plugins` table
    // here would override the updater's pinned configuration for the Mac release alone
    // while the tests above read only the shared file
    let configuration = app_json("tauri.macos.conf.json");
    assert_eq!(
        configuration
            .as_object()
            .expect("an object")
            .keys()
            .collect::<Vec<_>>(),
        ["app", "bundle"],
        "the macOS file may change the window and the bundle, and nothing the updater reads"
    );
}

#[test]
fn no_window_is_granted_an_updater_command() {
    for capability in ["main-window", "confirmation-window"] {
        let granted =
            app_json(&format!("capabilities/{capability}.json"))["permissions"].to_string();
        assert!(
            !granted.contains("updater"),
            "{capability} grants an updater permission: {granted}"
        );
    }
}

fn files_under(directory: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(directory).expect("a folder") {
        let path = entry.expect("an entry").path();
        if path.is_dir() {
            files.extend(files_under(&path));
        } else {
            files.push(path);
        }
    }
    files
}

#[test]
fn no_default_feature_workflow_or_task_enables_the_rehearsal_build() {
    let manifest =
        std::fs::read_to_string(format!("{}/../app/Cargo.toml", env!("CARGO_MANIFEST_DIR")))
            .expect("the app crate's manifest");
    // by lines, so a checkout with CRLF line ends reads the same table
    let mut lines = manifest.lines().map(str::trim);
    assert!(lines.any(|line| line == "[features]"), "a features table");
    let rehearsal: Vec<_> = lines
        .take_while(|line| !line.starts_with('['))
        .map(|line| line.split('#').next().unwrap_or_default().trim())
        .filter(|line| line.contains("rehearsal"))
        .collect();
    assert_eq!(
        rehearsal,
        [r#"rehearsal = ["tauri-shell", "winsafe?/advapi", "winsafe?/shell"]"#],
        "no default or other feature turns the rehearsal on"
    );
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let mut files = files_under(&root.join(".github"));
    files.push(root.join("mise.toml"));
    for file in files {
        let text = String::from_utf8_lossy(&std::fs::read(&file).expect("the file")).into_owned();
        assert!(
            !turns_on_the_rehearsal(&text),
            "{} turns on the rehearsal build",
            file.display()
        );
    }
}

/// whether a workflow or task file builds with the rehearsal feature: a flag that turns
/// every feature on, the package's feature path, or a feature or `--config` (`-c`) flag on a
/// command that names the rehearsal. A line is read as tokens split on whitespace and on `"`, `'`, `,`,
/// `[`, `]`, `;` and `&`, so a quoted command, an inline array and a command ended by `;`
/// are read like a bare one. A prose mention of the rehearsal, as in a comment, is not one.
/// A command continued with a backslash is read as one line. A YAML list with `- --features`
/// and `- rehearsal` on separate lines is not caught.
fn turns_on_the_rehearsal(text: &str) -> bool {
    text.replace("\\\n", " ").lines().any(|line| {
        let tokens: Vec<&str> = line
            .split(|c: char| c.is_whitespace() || "\"',[];&".contains(c))
            .filter(|token| !token.is_empty())
            .collect();
        // `cargo build` takes `-F`; the tauri CLI that the release workflows build with takes
        // `-f`, and both take the features as `--features`, or in the JSON of `--config`,
        // which the tauri CLI also takes as `-c`
        let flag = |token: &&str| {
            token.starts_with("--features")
                || token.starts_with("--config")
                || *token == "-c"
                || token.starts_with("-F")
                || token.starts_with("-f")
        };
        line.contains("marshal-app/rehearsal")
            || tokens.contains(&"--all-features")
            || (line.contains("rehearsal") && tokens.iter().any(flag))
    })
}

#[test]
fn the_rehearsal_scan_flags_each_form_of_turning_it_on_and_not_a_mention() {
    for on in [
        "cargo build --features rehearsal",
        "cargo build --features=rehearsal,fake-engine",
        "cargo build -F rehearsal",
        "cargo build -Frehearsal",
        "cargo tauri build -f rehearsal",
        "cargo tauri build -frehearsal",
        "cargo tauri build --config '{\"build\":{\"features\":[\"rehearsal\"]}}'",
        "cargo tauri build -c '{\"build\":{\"features\":[\"rehearsal\"]}}'",
        "cargo build --features marshal-app/rehearsal",
        "cargo build -p marshal-app --all-features",
        "cargo build --features \\\n  rehearsal",
        "run = \"cargo clippy --workspace --all-features\"",
        "run: \"cargo test --all-features\"",
        "args: [\"--all-features\"]",
        "args = [\"build\", \"--features\", \"rehearsal\"]",
        "cargo test --all-features;",
    ] {
        assert!(turns_on_the_rehearsal(on), "{on}");
    }
    for off in [
        "# the rehearsal build is made by hand on the Mac",
        "cargo test --features fake-engine",
        "cargo build -p marshal-app --locked",
        "name: Rehearsal notes",
    ] {
        assert!(!turns_on_the_rehearsal(off), "{off}");
    }
}
