//! the Mac's update against a local feed, throwaway-key fixtures and a temporary
//! Applications-like folder: the entry for this machine is taken only when it is newer, its
//! address is allowed, its signature verifies and names the feed's version, and the bundle
//! can be replaced; the bundle is exchanged in place; and the new bundle is opened only
//! after the old process has exited. The fixtures are described in
//! `tests/fixtures/mac-update/README.md`. A test that makes a folder unwritable fails when
//! run as root, which ignores the permission.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::thread::sleep;
use std::time::{Duration, Instant};

use marshal_session::{Children, Log, Processes};
use serde_json::json;
use tauri::test::{MockRuntime, mock_builder, mock_context, noop_assets};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

use super::macos::{Watched, bundle_of, install_failure, open_after_exit, replaceable};
use super::{Allowed, Downloaded, Feed, builds_download_allowed};

const ARCHIVE_NAME: &str = "marshal-1.4.0-macos-arm64.app.tar.gz";
const ARCHIVE: &[u8] =
    include_bytes!("../../tests/fixtures/mac-update/marshal-1.4.0-macos-arm64.app.tar.gz");
const KEY: &str = include_str!("../../tests/fixtures/mac-update/key.pub");
const SIGNED: &str = include_str!("../../tests/fixtures/mac-update/signed-1.4.0.sig");
const SIGNED_FOR_OLDER: &str = include_str!("../../tests/fixtures/mac-update/signed-1.3.0.sig");
const OTHER_KEYS: &str = include_str!("../../tests/fixtures/mac-update/unrelated-1.4.0.sig");

/// the version the mock app says it is.
const INSTALLED: &str = "1.0.0";

/// what the archive's executable says, which the installed one does not.
const UPDATED: &str = "#!/bin/sh\necho the updated Marshal\n";
const INSTALLED_EXECUTABLE: &str = "#!/bin/sh\necho the installed Marshal\n";

/// what the updater calls this machine in a feed.
fn machine() -> String {
    let arch = if cfg!(target_arch = "aarch64") {
        "aarch64"
    } else {
        "x86_64"
    };
    format!("darwin-{arch}")
}

// ---- a local feed

/// a server on the loopback, with each path it was asked for.
struct Local {
    base: String,
    asked: Arc<Mutex<Vec<String>>>,
}

impl Local {
    fn asked_for(&self, path: &str) -> usize {
        self.asked
            .lock()
            .unwrap()
            .iter()
            .filter(|asked| asked.as_str() == path)
            .count()
    }

    fn feed_address(&self) -> String {
        format!("{}/latest.json", self.base)
    }
}

/// serves what `routes` gives, a path and the bytes it answers with, once it is told its
/// own address, until the test ends.
async fn serve(routes: impl FnOnce(&str) -> Vec<(String, Vec<u8>)>) -> Local {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let routes = routes(&base);
    let asked = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&asked);
    tokio::spawn(async move {
        loop {
            let Ok((mut stream, _)) = listener.accept().await else {
                return;
            };
            let (routes, seen) = (routes.clone(), Arc::clone(&seen));
            tokio::spawn(async move {
                let mut request = Vec::new();
                let mut chunk = [0_u8; 1024];
                while !request.windows(4).any(|window| window == b"\r\n\r\n") {
                    match stream.read(&mut chunk).await {
                        Ok(0) | Err(_) => return,
                        Ok(read) => request.extend_from_slice(&chunk[..read]),
                    }
                }
                let text = String::from_utf8_lossy(&request).into_owned();
                let path = text
                    .lines()
                    .next()
                    .and_then(|line| line.split(' ').nth(1))
                    .unwrap_or_default()
                    .to_string();
                seen.lock().unwrap().push(path.clone());
                let (status, body) = match routes.iter().find(|(known, _)| *known == path) {
                    Some((_, body)) => ("200 OK", body.clone()),
                    None => ("404 Not Found", Vec::new()),
                };
                let head = format!(
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(head.as_bytes()).await;
                let _ = stream.write_all(&body).await;
                let _ = stream.shutdown().await;
            });
        }
    });
    Local { base, asked }
}

/// the feed for `version`, with one entry, under `platform`, for the archive at `address`.
fn feed_text(version: &str, platform: &str, address: &str, signature: &str) -> Vec<u8> {
    json!({
        "version": version,
        "platforms": { platform: { "url": address, "signature": signature.trim() } }
    })
    .to_string()
    .into_bytes()
}

/// a feed that offers `version` for this machine, signed as `signature` says, whose
/// archive is `served`.
async fn offering(version: &str, signature: &str, served: &[u8]) -> Local {
    let (version, signature, served) =
        (version.to_string(), signature.to_string(), served.to_vec());
    serve(move |base| {
        let address = format!("{base}/{ARCHIVE_NAME}");
        vec![
            (
                "/latest.json".to_string(),
                feed_text(&version, &machine(), &address, &signature),
            ),
            (format!("/{ARCHIVE_NAME}"), served),
        ]
    })
    .await
}

// ---- the app, its folder and its log

/// the mock app, with the updater plugin set as the app's own configuration is but for the
/// feed's address, the key and plain HTTP, which only a test allows.
fn app(feed: &str) -> tauri::App<MockRuntime> {
    let mut context = mock_context(noop_assets());
    context.package_info_mut().version = INSTALLED.parse().unwrap();
    context.config_mut().plugins.0.insert(
        "updater".to_string(),
        json!({
            "endpoints": [feed],
            "pubkey": KEY.trim(),
            "requireSignedVersion": true,
            "dangerousInsecureTransportProtocol": true,
        }),
    );
    mock_builder()
        .plugin(tauri_plugin_updater::Builder::new().build())
        .build(context)
        .unwrap()
}

#[derive(Default)]
struct Lines(Mutex<Vec<String>>);

impl Lines {
    fn all(&self) -> Vec<String> {
        self.0.lock().unwrap().clone()
    }
}

impl Log for Lines {
    fn info(&self, line: &str) {
        self.0.lock().unwrap().push(line.to_string());
    }

    fn warn(&self, line: &str) {
        self.0.lock().unwrap().push(line.to_string());
    }
}

/// a temporary folder that stands in for Applications, holding `Marshal.app`.
struct Applications {
    folder: PathBuf,
    bundle: PathBuf,
}

impl Applications {
    fn new(name: &str) -> Self {
        let folder =
            std::env::temp_dir().join(format!("marshal-updates-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        let bundle = folder.join("Marshal.app");
        fs::create_dir_all(bundle.join("Contents/MacOS")).unwrap();
        fs::write(
            bundle.join("Contents/MacOS/marshal-app"),
            INSTALLED_EXECUTABLE,
        )
        .unwrap();
        Self { folder, bundle }
    }

    fn executable(&self) -> PathBuf {
        self.bundle.join("Contents/MacOS/marshal-app")
    }

    fn entries(&self) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(&self.folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    }

    fn lock(&self) {
        fs::set_permissions(&self.folder, fs::Permissions::from_mode(0o555)).unwrap();
    }

    fn running(&self) -> String {
        fs::read_to_string(self.executable()).unwrap()
    }
}

impl Drop for Applications {
    fn drop(&mut self) {
        let _ = fs::set_permissions(&self.folder, fs::Permissions::from_mode(0o755));
        let _ = fs::remove_dir_all(&self.folder);
    }
}

/// the feed the app reads, from `local`, as the app runs in `applications`, taking any
/// address unless `allowed` says otherwise.
fn feed_of(
    app: &tauri::App<MockRuntime>,
    applications: &Applications,
    lines: &Arc<Lines>,
    allowed: Allowed,
) -> Feed<MockRuntime> {
    Feed::new(
        app.handle().clone(),
        Arc::clone(lines) as Arc<dyn Log>,
        applications.executable(),
        allowed,
    )
}

fn anywhere(_: &tauri::Url) -> Result<(), String> {
    Ok(())
}

/// the update the feed offers and the app takes.
async fn taken(
    version: &str,
    signature: &str,
    served: &[u8],
    applications: &Applications,
) -> Result<Option<Downloaded>, String> {
    let local = offering(version, signature, served).await;
    let app = app(&local.feed_address());
    let lines = Arc::new(Lines::default());
    feed_of(&app, applications, &lines, anywhere).fetch().await
}

// ---- accepting and refusing the Mac's entry

#[tokio::test]
async fn a_newer_signed_entry_for_this_machine_is_downloaded_and_exchanged_into_the_bundle() {
    let applications = Applications::new("takes");
    let downloaded = taken("1.4.0", SIGNED, ARCHIVE, &applications)
        .await
        .unwrap()
        .expect("the update is taken");
    assert_eq!(downloaded.update.version, "1.4.0");
    assert_eq!(downloaded.bundle, applications.bundle);
    assert_eq!(
        applications.running(),
        INSTALLED_EXECUTABLE,
        "nothing is installed yet"
    );

    downloaded.exchange().unwrap();

    assert_eq!(applications.running(), UPDATED);
    assert!(
        fs::read_to_string(applications.bundle.join("Contents/Info.plist"))
            .unwrap()
            .contains("1.4.0")
    );
    assert_eq!(
        applications.entries(),
        ["Marshal.app"],
        "the old bundle or a probe was left beside it"
    );
}

#[tokio::test]
async fn an_archive_with_a_changed_byte_is_refused_and_the_bundle_stays() {
    let applications = Applications::new("changed");
    let mut changed = ARCHIVE.to_vec();
    *changed.last_mut().unwrap() ^= 1;
    let refusal = taken("1.4.0", SIGNED, &changed, &applications)
        .await
        .err()
        .expect("the update is refused");
    assert!(refusal.contains("verification failed"), "{refusal}");
    assert_eq!(applications.running(), INSTALLED_EXECUTABLE);
}

#[tokio::test]
async fn a_signature_by_another_key_is_refused() {
    let applications = Applications::new("other-key");
    let refusal = taken("1.4.0", OTHER_KEYS, ARCHIVE, &applications)
        .await
        .err()
        .expect("the update is refused");
    assert!(refusal.contains("different key"), "{refusal}");
}

#[tokio::test]
async fn a_signature_made_for_another_version_than_the_feeds_is_refused() {
    let applications = Applications::new("version");
    let refusal = taken("1.4.0", SIGNED_FOR_OLDER, ARCHIVE, &applications)
        .await
        .err()
        .expect("the update is refused");
    assert!(
        refusal.contains("signed for version 1.3.0") && refusal.contains("announced version 1.4.0"),
        "{refusal}"
    );
}

#[tokio::test]
async fn an_equal_or_older_version_is_not_taken_and_nothing_is_downloaded() {
    let applications = Applications::new("not-newer");
    for offered in [INSTALLED, "0.9.0"] {
        let local = offering(offered, SIGNED, ARCHIVE).await;
        let app = app(&local.feed_address());
        let lines = Arc::new(Lines::default());
        let taken = feed_of(&app, &applications, &lines, anywhere).fetch().await;
        assert!(matches!(taken, Ok(None)), "{offered}");
        assert_eq!(local.asked_for(&format!("/{ARCHIVE_NAME}")), 0, "{offered}");
    }
}

#[tokio::test]
async fn a_feed_without_an_entry_for_this_machine_gives_nothing() {
    let applications = Applications::new("no-entry");
    let local = serve(|base| {
        vec![(
            "/latest.json".to_string(),
            feed_text(
                "1.4.0",
                "windows-x86_64",
                &format!("{base}/marshal-1.4.0-windows-x64.msi"),
                SIGNED,
            ),
        )]
    })
    .await;
    let app = app(&local.feed_address());
    let lines = Arc::new(Lines::default());
    let taken = feed_of(&app, &applications, &lines, anywhere).fetch().await;
    assert!(
        !matches!(taken, Ok(Some(_))),
        "a feed without this machine's entry was taken"
    );
    assert_eq!(applications.running(), INSTALLED_EXECUTABLE);
}

#[tokio::test]
async fn an_address_outside_the_repositorys_releases_is_refused_before_anything_is_downloaded() {
    let applications = Applications::new("address");
    let local = offering("1.4.0", SIGNED, ARCHIVE).await;
    let app = app(&local.feed_address());
    let lines = Arc::new(Lines::default());
    // the build's own rule, not the test's: the loopback is not under the releases
    let refusal = feed_of(&app, &applications, &lines, builds_download_allowed)
        .fetch()
        .await
        .err()
        .expect("the address is refused");
    assert!(refusal.contains("127.0.0.1"), "{refusal}");
    assert_eq!(local.asked_for(&format!("/{ARCHIVE_NAME}")), 0);
}

// ---- the bundle that cannot be replaced

#[tokio::test]
async fn a_bundle_in_a_folder_that_cannot_be_changed_is_neither_downloaded_nor_exchanged_and_is_logged_once_per_version()
 {
    let applications = Applications::new("locked");
    applications.lock();
    let archive = format!("/{ARCHIVE_NAME}");
    let local = offering("1.4.0", SIGNED, ARCHIVE).await;
    let app = app(&local.feed_address());
    let lines = Arc::new(Lines::default());
    let feed = feed_of(&app, &applications, &lines, anywhere);

    for _ in 0..3 {
        assert!(matches!(feed.fetch().await, Ok(None)));
    }
    assert_eq!(local.asked_for(&archive), 0, "an archive was downloaded");
    assert_eq!(applications.running(), INSTALLED_EXECUTABLE);
    let told = lines.all();
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(
        told[0].contains("1.4.0") && told[0].contains("cannot be changed"),
        "{told:?}"
    );

    // another version is told again
    let next = offering("1.5.0", SIGNED, ARCHIVE).await;
    let app = self::app(&next.feed_address());
    let feed = feed_of(&app, &applications, &lines, anywhere);
    assert!(matches!(feed.fetch().await, Ok(None)));
    assert_eq!(lines.all().len(), 2, "{:?}", lines.all());
}

#[tokio::test]
async fn a_bundle_made_unreplaceable_during_the_drain_is_not_exchanged_and_the_updater_is_not_called()
 {
    let applications = Applications::new("locked-late");
    let downloaded = taken("1.4.0", SIGNED, ARCHIVE, &applications)
        .await
        .unwrap()
        .expect("the update is taken");
    applications.lock();
    let refusal = downloaded.exchange().unwrap_err();
    assert!(refusal.contains("cannot be changed"), "{refusal}");
    assert_eq!(applications.running(), INSTALLED_EXECUTABLE);
}

#[test]
fn a_bundle_of_this_user_in_a_writable_folder_is_replaceable_and_no_probe_is_left() {
    let applications = Applications::new("writable");
    assert_eq!(replaceable(&applications.bundle), Ok(()));
    assert_eq!(applications.entries(), ["Marshal.app"]);
}

#[test]
fn a_bundle_in_a_read_only_folder_is_not_replaceable_and_no_probe_is_left() {
    let applications = Applications::new("read-only");
    applications.lock();
    let why = replaceable(&applications.bundle).unwrap_err();
    assert!(why.contains("cannot be changed"), "{why}");
    assert_eq!(applications.entries(), ["Marshal.app"]);
}

#[test]
fn a_bundle_that_is_not_there_is_not_replaceable() {
    let applications = Applications::new("missing");
    let why = replaceable(&applications.folder.join("Gone.app")).unwrap_err();
    assert!(why.contains("cannot be read"), "{why}");
}

#[test]
fn the_bundle_is_the_app_directory_three_levels_above_the_executable() {
    assert_eq!(
        bundle_of(Path::new(
            "/Applications/Marshal.app/Contents/MacOS/marshal-app"
        )),
        Ok(PathBuf::from("/Applications/Marshal.app"))
    );
    let why = bundle_of(Path::new("/tmp/target/debug/marshal-app")).unwrap_err();
    assert!(why.contains("is not inside an app bundle"), "{why}");
}

// ---- when the install fails

#[test]
fn a_previous_version_that_was_not_restored_is_reported_with_where_it_is_and_how_to_restore_it() {
    let kept = PathBuf::from("/Applications/Marshal (previous version).app");
    let why = install_failure(
        tauri_plugin_updater::Error::PreviousAppNotRestored(kept),
        Path::new("/Applications/Marshal.app"),
    );
    assert!(
        why.contains("/Applications/Marshal (previous version).app")
            && why.contains("move it back to /Applications/Marshal.app"),
        "{why}"
    );
}

#[test]
fn any_other_failure_is_reported_in_the_updaters_words() {
    let error = tauri_plugin_updater::Error::TempDirNotOnSameMountPoint;
    let words = error.to_string();
    assert_eq!(
        install_failure(error, Path::new("/Applications/Marshal.app")),
        words
    );
}

// ---- opening the new bundle

#[test]
fn the_new_bundle_is_opened_once_and_only_after_the_old_process_exits() {
    let applications = Applications::new("relaunch");
    let record = applications.folder.join("opened");
    let opener = applications.folder.join("open");
    fs::write(
        &opener,
        format!(
            "#!/bin/sh\nprintf '%s\\n' \"$1\" >> '{}'\n",
            record.display()
        ),
    )
    .unwrap();
    fs::set_permissions(&opener, fs::Permissions::from_mode(0o755)).unwrap();
    let mut old = Command::new("/bin/sleep").arg("30").spawn().unwrap();

    open_after_exit(&opener, old.id(), &applications.bundle).unwrap();
    sleep(Duration::from_secs(1));
    let early = record.exists();
    old.kill().unwrap();
    old.wait().unwrap();
    let until = Instant::now() + Duration::from_secs(5);
    while !record.exists() && Instant::now() < until {
        sleep(Duration::from_millis(50));
    }
    // long enough for a second opening to show
    sleep(Duration::from_millis(500));
    let opened = fs::read_to_string(&record);

    assert!(!early, "the bundle was opened while the old process ran");
    assert_eq!(
        opened.unwrap(),
        format!("{}\n", applications.bundle.display())
    );
}

// ---- watching the agent's process

#[tokio::test]
async fn a_process_the_app_did_not_start_is_seen_to_exit_by_its_start_time_and_a_missing_one_is_none()
 {
    let watched = Watched::new(Arc::new(Children::default()));
    let mut other = Command::new("/bin/sleep").arg("30").spawn().unwrap();
    let process = watched.open(other.id()).unwrap().expect("the process runs");
    assert!(!process.has_exited());
    assert!(!Arc::clone(&process).wait(Duration::from_millis(300)).await);
    other.kill().unwrap();
    other.wait().unwrap();
    assert!(process.wait(Duration::from_secs(5)).await);
    assert!(watched.open(other.id()).unwrap().is_none());
}
