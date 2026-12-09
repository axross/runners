//! what each way a check or a download fails is told as, against a local feed: the reason a
//! failed check carries, the failed update a signature that does not verify is, and the
//! failures that carry no reason. the updater is built on Windows and the Mac only, and the
//! servers answer on the loopback with throwaway keys and signatures.
#![allow(clippy::unwrap_used, clippy::panic)]

use std::sync::Arc;

use marshal_session::{CheckFailureReason, Checked, Log, Verified};
use tauri::Url;
use tauri::test::MockRuntime;
use tokio::net::TcpListener;

use super::Downloaded;
use super::support::{
    ARCHIVE, ARCHIVE_NAME, Applications, KEY, NOT_FOUND, OTHER_KEYS, SIGNED, SIGNED_FOR_OLDER,
    anywhere, app, app_trusting, feed_text, listen, machine, ok, respond, test_feed,
};

/// the feed crate's fixtures: a key, a file it signed, and a signature of that file that
/// names no version.
const UNVERSIONED_SIGNER: &str = include_str!("../../../feed/tests/fixtures/key.pub");
const UNVERSIONED_FILE: &[u8] = include_bytes!("../../../feed/tests/fixtures/release-file.bin");
const UNVERSIONED: &str = include_str!("../../../feed/tests/fixtures/unversioned.sig");

struct Silent;

impl Log for Silent {
    fn info(&self, _: &str) {}
    fn warn(&self, _: &str) {}
}

async fn check(
    address: &str,
    folder: &str,
    allowed: fn(&Url) -> Result<(), String>,
) -> Checked<Downloaded> {
    check_using(&app(address), address, folder, allowed).await
}

async fn check_using(
    app: &tauri::App<MockRuntime>,
    address: &str,
    folder: &str,
    allowed: fn(&Url) -> Result<(), String>,
) -> Checked<Downloaded> {
    let applications = Applications::new(&format!("failure-{folder}"));
    let feed = test_feed(
        app,
        Arc::new(Silent),
        applications.executable(),
        address,
        allowed,
    );
    feed.fetch().await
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

/// promises 100 bytes and sends five.
const BROKEN_OFF: &[u8] =
    b"HTTP/1.1 200 OK\r\nContent-Length: 100\r\nConnection: close\r\n\r\n{\"vers";

const REDIRECTS_TO_ITSELF: &[u8] =
    b"HTTP/1.1 302 Found\r\nLocation: /latest.json\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";

/// a server that answers every request, whatever its path, with `response` as it is, and the
/// address it listens on.
async fn answering(response: impl Into<Vec<u8>>) -> String {
    let response = response.into();
    let (listener, base) = listen().await;
    respond(listener, move |_| response.clone());
    base
}

async fn closed() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    format!("http://{}", listener.local_addr().unwrap())
}

/// the address of a feed that offers 1.4.0 for this machine, signed as `signature` says,
/// at the download address `download`.
async fn feed_offering(download: &str, signature: &str) -> String {
    let feed = feed_text("1.4.0", &machine(), download, signature);
    let base = answering(ok(&feed)).await;
    format!("{base}/latest.json")
}

/// the address of a feed whose download address is a server that answers `archive`.
async fn feed_serving(archive: impl Into<Vec<u8>>, signature: &str) -> String {
    let base = answering(archive).await;
    feed_offering(&format!("{base}/{ARCHIVE_NAME}"), signature).await
}

#[cfg(target_os = "macos")]
#[tokio::test]
async fn a_signed_update_for_this_machine_is_taken() {
    let address = feed_serving(ok(ARCHIVE), SIGNED).await;
    let checked = check(&address, "taken", anywhere).await;
    assert!(
        matches!(&checked, Checked::Verified(downloaded) if downloaded.version() == "1.4.0"),
        "the fixtures serve an update that verifies"
    );
}

#[tokio::test]
async fn a_feed_that_cannot_be_reached_is_unreachable() {
    let address = format!("{}/latest.json", closed().await);
    let (_, reason) = failed(check(&address, "unreachable", anywhere).await);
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
        let (_, reason) = failed(check(&address, "invalid", anywhere).await);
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
    let (why, reason) = failed(check(&address, "refused", refused).await);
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
        let (_, reason) = failed(check(&address, "download", anywhere).await);
        assert_eq!(
            reason,
            Some(CheckFailureReason::DownloadFailed {
                version: "1.4.0".into()
            }),
            "{case}"
        );
    }
}

/// a download whose signature must not verify, and what the updater says of it.
struct Unverified {
    case: &'static str,
    archive: Vec<u8>,
    signature: &'static str,
    key: &'static str,
    says: &'static str,
}

fn unverified(
    case: &'static str,
    archive: &[u8],
    signature: &'static str,
    says: &'static str,
) -> Unverified {
    Unverified {
        case,
        archive: archive.to_vec(),
        signature,
        key: KEY,
        says,
    }
}

#[tokio::test]
async fn a_signature_that_does_not_verify_is_a_failed_update_of_that_version() {
    let mut changed = ARCHIVE.to_vec();
    *changed.last_mut().unwrap() ^= 1;
    let cases = [
        unverified("a changed byte", &changed, SIGNED, "verification failed"),
        unverified("another key", ARCHIVE, OTHER_KEYS, "different key"),
        unverified(
            "another version",
            ARCHIVE,
            SIGNED_FOR_OLDER,
            "the signature names version 1.3.0",
        ),
        unverified(
            "no base64",
            ARCHIVE,
            "not base64!",
            "the signature is not base64",
        ),
        // the base64 of two bytes that are no UTF-8
        unverified("no text", ARCHIVE, "//4=", "the signature is not text"),
        Unverified {
            key: UNVERSIONED_SIGNER,
            ..unverified(
                "no version",
                UNVERSIONED_FILE,
                UNVERSIONED,
                "the signature names no version",
            )
        },
    ];
    for Unverified {
        case,
        archive,
        signature,
        key,
        says,
    } in cases
    {
        let address = feed_serving(ok(&archive), signature).await;
        let checked = check_using(
            &app_trusting(&[&address], key),
            &address,
            "signed",
            anywhere,
        )
        .await;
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
        let (_, reason) = failed(check(&address, "neutral", anywhere).await);
        assert_eq!(reason, None, "{case}");
    }
}

#[tokio::test]
async fn a_feed_that_answers_with_no_release_logs_the_updaters_own_words() {
    let address = format!("{}/latest.json", answering(NOT_FOUND).await);
    let (why, _) = failed(check(&address, "words", anywhere).await);
    assert_eq!(why, "Could not fetch a valid release JSON from the remote");
}

#[cfg(target_os = "macos")]
#[tokio::test]
async fn an_updater_that_cannot_be_built_is_a_failed_check_with_no_reason() {
    let address = feed_serving(ok(ARCHIVE), SIGNED).await;
    let (why, reason) =
        failed(check_using(&app_trusting(&[], KEY), &address, "empty", anywhere).await);
    assert_eq!(why, "Updater does not have any endpoints set.");
    assert_eq!(reason, None);
}

#[cfg(windows)]
#[tokio::test]
async fn the_native_handoff_needs_only_the_verified_artifact() {
    use super::support::{MSI, MSI_KEY, MSI_SIGNATURE};

    let base = answering(ok(MSI)).await;
    let address = feed_offering(&format!("{base}/marshal.msi"), MSI_SIGNATURE).await;
    let checked = check_using(&app_trusting(&[], MSI_KEY), &address, "native", anywhere).await;
    let Checked::Verified(downloaded) = checked else {
        panic!("the signed MSI must reach the native installer handoff");
    };
    assert_eq!(downloaded.version(), "1.4.0");
    assert_eq!(downloaded.artifact.bytes(), MSI);
}

#[cfg(windows)]
#[tokio::test]
async fn a_signed_mac_archive_in_the_windows_entry_is_rejected_before_drain() {
    let base = answering(ok(ARCHIVE)).await;
    let address = feed_offering(&format!("{base}/marshal.msi"), SIGNED).await;
    let (why, reason) = failed(check(&address, "wrong-package", anywhere).await);
    assert_eq!(
        why,
        "The signed Windows update is missing the MSI file header."
    );
    assert_eq!(reason, Some(CheckFailureReason::FeedContentsInvalid));
}

#[tokio::test]
async fn a_feed_with_no_entry_for_this_machine_is_no_entry() {
    let entry = feed_text("1.4.0", "plan9-x86_64", "https://example.invalid/x", SIGNED);
    let address = format!("{}/latest.json", answering(ok(&entry)).await);
    let checked = check(&address, "no-entry", anywhere).await;
    assert!(matches!(checked, Checked::NoEntry));
}
