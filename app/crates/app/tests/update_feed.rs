//! compares Marshal's signed-update client with the pinned Tauri verifier on the release
//! dry run's signed MSI and Mac archive. The native merge checks supply the artifacts in
//! `MARSHAL_UPDATE_FEED_DIR`.
#![cfg(any(windows, target_os = "macos"))]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::path::PathBuf;

use marshal_app::update_client::{Client, Selection};
use marshal_feed::Refusal;
#[cfg(windows)]
use marshal_updater_parity::updater as tauri_plugin_updater;
use serde_json::Value;
use tauri::test::{mock_builder, mock_context, noop_assets};
use tauri_plugin_updater::{Error, UpdaterExt};

const INSTALLED: &str = "0.0.0-0";

#[cfg(windows)]
const PLATFORM: &str = "windows-x86_64";
#[cfg(target_os = "macos")]
const PLATFORM: &str = "darwin-aarch64";

/// minisign's wording for a file that does not match its signature.
const VERIFICATION_FAILED: &str = "The signature verification failed";

/// minisign's wording for a signature made under another key than the one given.
const DIFFERENT_KEY: &str = "The signature was created with a different key than the one provided";

fn directory() -> PathBuf {
    PathBuf::from(
        std::env::var_os("MARSHAL_UPDATE_FEED_DIR")
            .expect("MARSHAL_UPDATE_FEED_DIR must name the feed round trip's files"),
    )
}

fn read(name: &str) -> Vec<u8> {
    let path = directory().join(name);
    std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

fn verify(
    feed_name: &str,
    installed_key: &str,
    tamper: bool,
) -> (Result<(), Error>, Result<(), Refusal>) {
    let public_key = String::from_utf8(read(installed_key)).unwrap();
    let public_key = public_key.trim();
    let mut configuration: Value =
        serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
    let mut updater = configuration["plugins"]["updater"].take();
    updater["pubkey"] = Value::from(public_key);
    let mut context = mock_context(noop_assets());
    context.package_info_mut().version = INSTALLED.parse().unwrap();
    context
        .config_mut()
        .plugins
        .0
        .insert("updater".to_string(), updater);
    let app = mock_builder()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .build(context)
        .unwrap();
    let feed = read(feed_name);
    let old = app
        .updater_builder()
        .build()
        .unwrap()
        .restore_update(serde_json::from_slice(&feed).unwrap())
        .unwrap()
        .expect("the feed offers an update");
    let client = Client::production().unwrap();
    let Selection::Available(offer) = client.select(&feed, INSTALLED, PLATFORM).unwrap() else {
        panic!("the client must select the release for {PLATFORM}");
    };
    let filename = old
        .download_url
        .path_segments()
        .unwrap()
        .next_back()
        .unwrap();
    let mut bytes = read(filename);
    if tamper {
        *bytes.last_mut().expect("the update file is not empty") ^= 1;
    }
    assert_eq!(offer.version(), old.version);
    (old.verify(&bytes), offer.verify(&bytes, public_key))
}

/// the plugin's signature check refused, in minisign's wording for why, which tells a
/// signature that does not verify from a feed or a key the plugin could not read.
fn assert_refused_by_minisign(refusal: &Error, wording: &str) {
    assert!(matches!(refusal, Error::Minisign(_)), "{refusal}");
    assert_eq!(refusal.to_string(), wording);
}

#[test]
fn both_paths_reject_malformed_static_metadata_even_for_a_current_release() {
    let client = Client::production().unwrap();
    let base = serde_json::json!({
        "version": "1.4.0",
        "platforms": { PLATFORM: { "url": marshal_feed::release_address("1.4.0", "artifact"), "signature": "fixture" } }
    });
    let mut wrong_date = base.clone();
    wrong_date["pub_date"] = "yesterday".into();
    let mut wrong_type = base.clone();
    wrong_type["pub_date"] = 123.into();
    let mut wrong_url = base;
    wrong_url["platforms"]["other"] =
        serde_json::json!({ "url": "/relative", "signature": "fixture" });
    for feed in [wrong_date, wrong_type, wrong_url] {
        let result = client.select(&serde_json::to_vec(&feed).unwrap(), "1.4.0", PLATFORM);
        assert!(matches!(
            result,
            Err(marshal_app::update_client::Error::Contents(_))
        ));
        assert!(serde_json::from_value::<tauri_plugin_updater::RemoteRelease>(feed).is_err());
    }
}

#[test]
#[ignore = "needs the feed round trip's files in MARSHAL_UPDATE_FEED_DIR"]
fn both_verifiers_accept_the_old_and_new_keys_at_their_respective_rotation_steps() {
    for (feed, key) in [
        ("latest.json", "update.pub"),
        ("latest-another-key.json", "other.pub"),
    ] {
        let (old, new) = verify(feed, key, false);
        old.unwrap();
        new.unwrap();
    }
}

#[test]
#[ignore = "needs the feed round trip's files in MARSHAL_UPDATE_FEED_DIR"]
fn both_verifiers_refuse_a_changed_file_and_the_other_rotations_key() {
    for (feed, key, tamper, reason) in [
        ("latest.json", "update.pub", true, VERIFICATION_FAILED),
        ("latest.json", "other.pub", false, DIFFERENT_KEY),
        (
            "latest-another-key.json",
            "update.pub",
            false,
            DIFFERENT_KEY,
        ),
    ] {
        let (old, new) = verify(feed, key, tamper);
        assert_refused_by_minisign(&old.unwrap_err(), reason);
        assert_eq!(new, Err(Refusal::Signature(reason.to_owned())));
    }
}

#[test]
#[ignore = "needs the feed round trip's files in MARSHAL_UPDATE_FEED_DIR"]
fn both_verifiers_require_the_signature_to_name_the_announced_version() {
    let (old, new) = verify("latest-no-version.json", "update.pub", false);
    assert!(matches!(old, Err(Error::MissingSignedVersion)));
    assert!(matches!(
        new,
        Err(Refusal::SignedVersion { signed: None, .. })
    ));

    let (old, new) = verify("latest-another-version.json", "update.pub", false);
    assert!(matches!(old, Err(Error::SignedVersionMismatch { .. })));
    assert!(
        matches!(new, Err(Refusal::SignedVersion { signed: Some(version), .. }) if version == "9.9.9")
    );
}
