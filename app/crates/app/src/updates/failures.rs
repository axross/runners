//! what each way a check or a download fails is told as, against a local feed: the reason a
//! failed check carries, the failed update a signature that does not verify is, and the
//! failures that carry no reason. These build wherever the updater does, on Windows and on the
//! Mac, so the Mac's own tests in `tests.rs` share the fixtures and the mock app from here.
//! The servers answer on the loopback, and the keys and signatures are throwaway ones.
#![allow(clippy::unwrap_used, clippy::panic, clippy::indexing_slicing)]

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use marshal_session::{CheckFailureReason, Checked, Log};
use serde_json::json;
use tauri::Url;
use tauri::test::{MockRuntime, mock_builder, mock_context, noop_assets};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use super::{Allowed, Downloaded, Feed};

pub(super) const ARCHIVE_NAME: &str = "marshal-1.4.0-macos-arm64.app.tar.gz";
pub(super) const ARCHIVE: &[u8] =
    include_bytes!("../../tests/fixtures/mac-update/marshal-1.4.0-macos-arm64.app.tar.gz");
pub(super) const KEY: &str = include_str!("../../tests/fixtures/mac-update/key.pub");
pub(super) const SIGNED: &str = include_str!("../../tests/fixtures/mac-update/signed-1.4.0.sig");
pub(super) const SIGNED_FOR_OLDER: &str =
    include_str!("../../tests/fixtures/mac-update/signed-1.3.0.sig");
pub(super) const OTHER_KEYS: &str =
    include_str!("../../tests/fixtures/mac-update/unrelated-1.4.0.sig");

/// the feed crate's fixtures: a key, a file it signed, and a signature of that file that
/// names no version.
const UNVERSIONED_KEY: &str = include_str!("../../../feed/tests/fixtures/key.pub");
const UNVERSIONED_FILE: &[u8] = include_bytes!("../../../feed/tests/fixtures/release-file.bin");
const UNVERSIONED: &str = include_str!("../../../feed/tests/fixtures/unversioned.sig");

/// the version the mock app says it is.
pub(super) const INSTALLED: &str = "1.0.0";

/// what the updater calls this machine in a feed.
pub(super) fn machine() -> String {
    let os = if cfg!(windows) { "windows" } else { "darwin" };
    let arch = if cfg!(target_arch = "aarch64") {
        "aarch64"
    } else {
        "x86_64"
    };
    format!("{os}-{arch}")
}

/// the mock app, with the updater plugin set as the app's own configuration is but for the
/// feed's address, the key and plain HTTP, which only a test allows.
pub(super) fn app(feed: &str) -> tauri::App<MockRuntime> {
    app_trusting(feed, KEY)
}

/// the same, trusting the public key `key`.
pub(super) fn app_trusting(feed: &str, key: &str) -> tauri::App<MockRuntime> {
    let mut context = mock_context(noop_assets());
    context.package_info_mut().version = INSTALLED.parse().unwrap();
    context.config_mut().plugins.0.insert(
        "updater".to_string(),
        json!({
            "endpoints": [feed],
            "pubkey": key.trim(),
            "requireSignedVersion": true,
            "dangerousInsecureTransportProtocol": true,
        }),
    );
    mock_builder()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .build(context)
        .unwrap()
}

struct Silent;

impl Log for Silent {
    fn info(&self, _: &str) {}
    fn warn(&self, _: &str) {}
}

/// a temporary folder holding a `Marshal.app`, where the Mac's check looks for the bundle it
/// would replace.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let folder =
            std::env::temp_dir().join(format!("marshal-failures-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(folder.join("Marshal.app/Contents/MacOS")).unwrap();
        Self(folder)
    }

    fn executable(&self) -> PathBuf {
        self.0.join("Marshal.app/Contents/MacOS/marshal-app")
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// what a check of the feed `app` reads finds, taking the download addresses `allowed` takes.
async fn check(app: &tauri::App<MockRuntime>, name: &str, allowed: Allowed) -> Checked<Downloaded> {
    let folder = Folder::new(name);
    let feed = Feed::new(
        app.handle().clone(),
        Arc::new(Silent),
        folder.executable(),
        allowed,
    );
    feed.fetch().await
}

fn anywhere(_: &Url) -> Result<(), String> {
    Ok(())
}

fn refused(_: &Url) -> Result<(), String> {
    Err("not under the releases".to_string())
}

/// the log text and the reason of a failed check; the check found nothing else.
fn failed(checked: Checked<Downloaded>) -> (String, Option<CheckFailureReason>) {
    match checked {
        Checked::Failed { why, reason } => (why, reason),
        Checked::NotVerified { version, why } => {
            panic!("a failed update, not a failed check: {version}: {why}")
        }
        Checked::Verified(_) => panic!("the update was taken"),
        _ => panic!("the check did not fail"),
    }
}

// ---- servers

/// the answer a server gives: a status line, headers and the body.
fn ok(body: &[u8]) -> Vec<u8> {
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    [head.as_bytes(), body].concat()
}

const NOT_FOUND: &[u8] =
    b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";

/// promises 100 bytes and sends five.
const BROKEN_OFF: &[u8] =
    b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\nConnection: close\r\n\r\n{\"vers";

const REDIRECTS_TO_ITSELF: &[u8] =
    b"HTTP/1.1 302 Found\r\nLocation: /latest.json\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";

/// the address of a port nothing listens on.
async fn closed() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    format!("http://{}", listener.local_addr().unwrap())
}

/// a server that answers every request, whatever its path, with `response` as it is, and the
/// address it listens on.
async fn answering(response: impl Into<Vec<u8>>) -> String {
    let response: Arc<[u8]> = response.into().into();
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let response = Arc::clone(&response);
            tokio::spawn(async move {
                // the whole request is read first, as a close with unread bytes resets the
                // connection and the client would not see the answer
                let mut request = Vec::new();
                let mut chunk = [0_u8; 1024];
                while !request.windows(4).any(|window| window == b"\r\n\r\n") {
                    match stream.read(&mut chunk).await {
                        Ok(0) | Err(_) => return,
                        Ok(read) => request.extend_from_slice(&chunk[..read]),
                    }
                }
                let _ = stream.write_all(&response).await;
                let _ = stream.shutdown().await;
            });
        }
    });
    base
}

/// the address of a feed that offers 1.4.0 for this machine, signed as `signature` says,
/// at the download address `download`.
async fn feed_offering(download: &str, signature: &str) -> String {
    let feed = json!({
        "version": "1.4.0",
        "platforms": { machine(): { "url": download, "signature": signature.trim() } }
    });
    let base = answering(ok(feed.to_string().as_bytes())).await;
    format!("{base}/latest.json")
}

/// the address of a feed whose download address is a server that answers `archive`.
async fn feed_serving(archive: impl Into<Vec<u8>>, signature: &str) -> String {
    let base = answering(archive).await;
    feed_offering(&format!("{base}/{ARCHIVE_NAME}"), signature).await
}

// ---- the tests

#[tokio::test]
async fn a_signed_update_for_this_machine_is_taken() {
    let address = feed_serving(ok(ARCHIVE), SIGNED).await;
    let checked = check(&app(&address), "taken", anywhere).await;
    assert!(
        matches!(&checked, Checked::Verified(downloaded) if downloaded.update.version == "1.4.0"),
        "the fixtures serve an update that verifies"
    );
}

#[tokio::test]
async fn a_feed_that_cannot_be_reached_is_unreachable() {
    let address = format!("{}/latest.json", closed().await);
    let (_, reason) = failed(check(&app(&address), "unreachable", anywhere).await);
    assert_eq!(reason, Some(CheckFailureReason::FeedUnreachable));
}

#[tokio::test]
async fn an_answer_that_is_no_release_is_a_feed_with_invalid_contents() {
    let answers: [(&str, &[u8]); 4] = [
        ("not JSON", b"this is not JSON"),
        ("JSON that names no version", br#"{"platforms":{}}"#),
        ("JSON that names no download", br#"{"version":"1.4.0"}"#),
        ("JSON that is no object", b"[]"),
    ];
    for (case, answer) in answers {
        let address = format!("{}/latest.json", answering(ok(answer)).await);
        let (_, reason) = failed(check(&app(&address), "invalid", anywhere).await);
        assert_eq!(
            reason,
            Some(CheckFailureReason::FeedContentsInvalid),
            "{case}"
        );
    }
}

#[tokio::test]
async fn a_download_address_the_build_refuses_is_refused() {
    // the archive is there and verifies, so that only the refusal keeps it from being taken
    let address = feed_serving(ok(ARCHIVE), SIGNED).await;
    let (why, reason) = failed(check(&app(&address), "refused", refused).await);
    assert_eq!(why, "not under the releases");
    assert_eq!(reason, Some(CheckFailureReason::DownloadAddressRefused));
}

#[tokio::test]
async fn a_download_that_does_not_come_is_a_failed_download_of_that_version() {
    let unreachable = format!("{}/{ARCHIVE_NAME}", closed().await);
    let feeds = [
        (
            "an answer other than success",
            feed_serving(NOT_FOUND, SIGNED).await,
        ),
        (
            "a download that breaks off",
            feed_serving(BROKEN_OFF, SIGNED).await,
        ),
        (
            "a download address nothing answers",
            feed_offering(&unreachable, SIGNED).await,
        ),
    ];
    for (case, address) in feeds {
        let (_, reason) = failed(check(&app(&address), "download", anywhere).await);
        assert_eq!(
            reason,
            Some(CheckFailureReason::DownloadFailed {
                version: "1.4.0".into()
            }),
            "{case}"
        );
    }
}

#[tokio::test]
async fn a_signature_that_does_not_verify_is_a_failed_update_of_that_version() {
    let mut changed = ARCHIVE.to_vec();
    *changed.last_mut().unwrap() ^= 1;
    // (the case, the archive, its signature, the key, and what the updater says)
    let unverified: [(&str, Vec<u8>, &str, &str, &str); 6] = [
        (
            "a changed byte",
            changed,
            SIGNED,
            KEY,
            "verification failed",
        ),
        (
            "another key",
            ARCHIVE.to_vec(),
            OTHER_KEYS,
            KEY,
            "different key",
        ),
        (
            "another version",
            ARCHIVE.to_vec(),
            SIGNED_FOR_OLDER,
            KEY,
            "signed for version 1.3.0",
        ),
        ("no base64", ARCHIVE.to_vec(), "not base64!", KEY, "Invalid"),
        // the base64 of two bytes that are no UTF-8
        (
            "no text",
            ARCHIVE.to_vec(),
            "//4=",
            KEY,
            "could not be decoded",
        ),
        (
            "no version",
            UNVERSIONED_FILE.to_vec(),
            UNVERSIONED,
            UNVERSIONED_KEY,
            "does not specify the version",
        ),
    ];
    for (case, archive, signature, key, says) in unverified {
        let address = feed_serving(ok(&archive), signature).await;
        let checked = check(&app_trusting(&address, key), "signed", anywhere).await;
        let Checked::NotVerified { version, why } = checked else {
            panic!("{case}: not a failed update");
        };
        assert_eq!(version, "1.4.0", "{case}");
        assert!(why.contains(says), "{case}: {why}");
    }
}

#[tokio::test]
async fn the_failures_that_say_nothing_are_failed_checks_with_no_reason() {
    let feeds = [
        ("no release file (a 404)", NOT_FOUND),
        ("an answer that breaks off", BROKEN_OFF),
        ("a redirect that fails", REDIRECTS_TO_ITSELF),
    ];
    for (case, answer) in feeds {
        let address = format!("{}/latest.json", answering(answer).await);
        let (_, reason) = failed(check(&app(&address), "neutral", anywhere).await);
        assert_eq!(reason, None, "{case}");
    }
}

#[tokio::test]
async fn a_feed_that_answers_with_no_release_logs_the_updaters_own_words() {
    let address = format!("{}/latest.json", answering(NOT_FOUND).await);
    let (why, _) = failed(check(&app(&address), "words", anywhere).await);
    assert_eq!(why, "Could not fetch a valid release JSON from the remote");
}
