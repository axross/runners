//! what the updater's tests share, which build on Windows and on the Mac: the throwaway-key
//! fixtures, the mock app that reads a feed, a server on the loopback that plays the feed and
//! the archive, and a folder that stands in for Applications.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

use marshal_session::Log;
use serde_json::json;
use tauri::test::{MockRuntime, mock_builder, mock_context, noop_assets};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

pub(super) const ARCHIVE_NAME: &str = "marshal-1.4.0-macos-arm64.app.tar.gz";
pub(super) const ARCHIVE: &[u8] =
    include_bytes!("../../tests/fixtures/mac-update/marshal-1.4.0-macos-arm64.app.tar.gz");
pub(super) const KEY: &str = include_str!("../../tests/fixtures/mac-update/key.pub");
pub(super) const SIGNED: &str = include_str!("../../tests/fixtures/mac-update/signed-1.4.0.sig");
pub(super) const SIGNED_FOR_OLDER: &str =
    include_str!("../../tests/fixtures/mac-update/signed-1.3.0.sig");
pub(super) const OTHER_KEYS: &str =
    include_str!("../../tests/fixtures/mac-update/unrelated-1.4.0.sig");

// An empty Windows Installer database signed for 1.4.0 with a throwaway key.
#[cfg(windows)]
pub(super) const MSI: &[u8] = include_bytes!("../../tests/fixtures/windows-update/empty.msi");
#[cfg(windows)]
pub(super) const MSI_KEY: &str = include_str!("../../tests/fixtures/windows-update/key.pub");
#[cfg(windows)]
pub(super) const MSI_SIGNATURE: &str =
    include_str!("../../tests/fixtures/windows-update/empty.msi.sig");

/// the version the mock app says it is.
pub(super) const INSTALLED: &str = "1.0.0";
pub(super) const INSTALLED_EXECUTABLE: &str = "#!/bin/sh\necho the installed Marshal\n";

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

/// A mock app using the test feed and key. The Mac registers its installer plugin.
pub(super) fn app(feed: &str) -> tauri::App<MockRuntime> {
    app_trusting(&[feed], KEY)
}

/// the same, reading the feeds at `endpoints` and trusting the public key `key`.
pub(super) fn app_trusting(endpoints: &[&str], key: &str) -> tauri::App<MockRuntime> {
    let mut context = mock_context(noop_assets());
    context.package_info_mut().version = INSTALLED.parse().unwrap();
    context.config_mut().plugins.0.insert(
        "updater".to_string(),
        json!({
            "endpoints": endpoints,
            "pubkey": key.trim(),
            "requireSignedVersion": true,
            "dangerousInsecureTransportProtocol": true,
        }),
    );
    let builder = mock_builder();
    #[cfg(target_os = "macos")]
    let builder = builder.plugin(super::plugin());
    builder.build(context).unwrap()
}

pub(super) fn test_feed(
    app: &tauri::App<MockRuntime>,
    log: Arc<dyn Log>,
    executable: PathBuf,
    endpoint: &str,
    allowed: fn(&tauri::Url) -> Result<(), String>,
) -> super::Feed<MockRuntime> {
    let key = app.config().plugins.0["updater"]["pubkey"]
        .as_str()
        .unwrap();
    super::Feed::for_installation(app.handle(), log, executable, true, || {
        crate::update_client::Client::local(endpoint.parse().unwrap(), key.to_string(), allowed)
    })
    .unwrap()
}

/// the feed for `version`, with one entry, under `platform`, for the archive at `address`.
pub(super) fn feed_text(version: &str, platform: &str, address: &str, signature: &str) -> Vec<u8> {
    json!({
        "version": version,
        "platforms": { platform: { "url": address, "signature": signature.trim() } }
    })
    .to_string()
    .into_bytes()
}

/// the answer a server gives: a status line, headers and the body.
pub(super) fn ok(body: &[u8]) -> Vec<u8> {
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    [head.as_bytes(), body].concat()
}

pub(super) const NOT_FOUND: &[u8] =
    b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";

/// a port on the loopback and its address, before anything answers on it.
pub(super) async fn listen() -> (TcpListener, String) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    (listener, base)
}

/// answers each request on `listener` with what `answer` gives for its path, as it is,
/// until the test ends.
pub(super) fn respond(
    listener: TcpListener,
    answer: impl Fn(&str) -> Vec<u8> + Send + Sync + 'static,
) {
    let answer = Arc::new(answer);
    tokio::spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let answer = Arc::clone(&answer);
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
                let text = String::from_utf8_lossy(&request).into_owned();
                let path = text
                    .lines()
                    .next()
                    .and_then(|line| line.split(' ').nth(1))
                    .unwrap_or_default();
                let _ = stream.write_all(&answer(path)).await;
                let _ = stream.shutdown().await;
            });
        }
    });
}

pub(super) fn anywhere(_: &tauri::Url) -> Result<(), String> {
    Ok(())
}

/// a temporary folder that stands in for Applications, holding `Marshal.app`.
pub(super) struct Applications {
    pub(super) folder: PathBuf,
    pub(super) bundle: PathBuf,
}

impl Applications {
    pub(super) fn new(name: &str) -> Self {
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

    pub(super) fn executable(&self) -> PathBuf {
        self.bundle.join("Contents/MacOS/marshal-app")
    }
}

impl Drop for Applications {
    fn drop(&mut self) {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&self.folder, fs::Permissions::from_mode(0o755));
        }
        let _ = fs::remove_dir_all(&self.folder);
    }
}
