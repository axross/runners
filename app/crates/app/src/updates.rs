//! the app's update seams, on Windows and the Mac: Tauri's updater plugin reads the feed,
//! downloads the update and verifies its signature, and installs it, the MSI on Windows and
//! the app bundle on the Mac; a watch on the agent's process tells when it has exited. The
//! session drives them (see `marshal-session`).

#[cfg(test)]
mod failures;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(feature = "rehearsal")]
pub mod rehearsal;
#[cfg(all(test, target_os = "macos"))]
mod tests;
#[cfg(windows)]
mod windows;

use std::error::Error as _;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use marshal_session::{
    CheckFailureReason, Checked, Children, InstallError, Later, Log, Processes, Updater, Verified,
};
use tauri::{AppHandle, Runtime, Url};
use tauri_plugin_updater::{Error, Update, UpdaterExt};

/// the longest a read of the feed takes.
const CHECK_WITHIN: Duration = Duration::from_secs(30);

/// the longest the update's download takes.
const DOWNLOAD_WITHIN: Duration = Duration::from_secs(10 * 60);

/// whether a download address is one this build takes: the committed prefix, or the
/// rehearsal's own.
type Allowed = fn(&Url) -> Result<(), String>;

#[cfg(not(feature = "rehearsal"))]
fn committed_public_key() -> Result<String, String> {
    marshal_feed::committed_public_key().map_err(|error| error.to_string())
}

#[cfg(not(feature = "rehearsal"))]
fn builds_download_allowed(address: &Url) -> Result<(), String> {
    marshal_feed::download_allowed(address).map_err(|refusal| refusal.to_string())
}

#[cfg(feature = "rehearsal")]
use rehearsal::{download_allowed as builds_download_allowed, public_key as committed_public_key};

/// the updater plugin, registered in the app mode only.
#[must_use]
pub fn plugin<R: Runtime>() -> tauri::plugin::TauriPlugin<R, tauri_plugin_updater::Config> {
    tauri_plugin_updater::Builder::new().build()
}

/// the watch on the agent's process: a process handle.
#[cfg(windows)]
#[must_use]
pub fn processes(_children: Arc<Children>) -> Arc<dyn Processes> {
    Arc::new(windows::Handles)
}

/// the watch on the agent's process: the child this app started, or else `/bin/ps`.
#[cfg(target_os = "macos")]
#[must_use]
pub fn processes(children: Arc<Children>) -> Arc<dyn Processes> {
    Arc::new(macos::Watched::new(children))
}

/// the feed, or `None` when this build has no committed update-feed key, or when this copy
/// does not run in place (`in_place` false): a Mac copy outside Applications starts no
/// agent and replaces nothing, so it downloads no update. A development build gets the
/// feed too; the session never checks at `0.0.0-dev`. `executable` is the file this app
/// runs from, which on the Mac says which bundle an update replaces.
#[must_use]
pub fn feed<R: Runtime>(
    app: &AppHandle<R>,
    log: Arc<dyn Log>,
    executable: std::path::PathBuf,
    in_place: bool,
) -> Option<Arc<dyn Updater>> {
    if !in_place {
        return None;
    }
    let key = committed_public_key().ok()?;
    if key.trim().is_empty() {
        return None;
    }
    Some(Arc::new(Feed::new(
        app.clone(),
        log,
        executable,
        builds_download_allowed,
    )))
}

struct Feed<R: Runtime> {
    app: AppHandle<R>,
    log: Arc<dyn Log>,
    /// the version whose refusal was last logged, so a refusal is logged once per version
    /// and not at each hourly check.
    told: Arc<Mutex<Option<String>>>,
    allowed: Allowed,
    /// the file this app runs from.
    executable: std::path::PathBuf,
}

impl<R: Runtime> Clone for Feed<R> {
    fn clone(&self) -> Self {
        Self {
            app: self.app.clone(),
            log: Arc::clone(&self.log),
            told: Arc::clone(&self.told),
            allowed: self.allowed,
            executable: self.executable.clone(),
        }
    }
}

impl<R: Runtime> Feed<R> {
    fn new(
        app: AppHandle<R>,
        log: Arc<dyn Log>,
        executable: std::path::PathBuf,
        allowed: Allowed,
    ) -> Self {
        Self {
            app,
            log,
            told: Arc::default(),
            allowed,
            executable,
        }
    }

    /// reads the feed and, for an update this app takes, downloads it, which verifies its
    /// signature and the version it names.
    async fn fetch(&self) -> Checked<Downloaded> {
        let builder = self.app.updater_builder().timeout(CHECK_WITHIN);
        // on the Mac the bundle an update replaces is the one this executable is in
        #[cfg(target_os = "macos")]
        let builder = builder.executable_path(&self.executable);
        let updater = match builder.build() {
            Ok(updater) => updater,
            Err(error) => return failed(&error, None),
        };
        let found = match updater.check().await {
            Ok(found) => found,
            // a feed with no entry for this platform is not a failure to log at each hourly
            // check
            Err(Error::TargetNotFound(_) | Error::TargetsNotFound(_)) => {
                return Checked::NoEntry;
            }
            Err(error) => return failed(&error, feed_failure(&error)),
        };
        let Some(mut update) = found else {
            return Checked::UpToDate;
        };
        if let Err(why) = (self.allowed)(&update.download_url) {
            return Checked::Failed {
                why,
                reason: Some(CheckFailureReason::DownloadAddressRefused),
            };
        }
        // on the Mac the bundle is exchanged in place, so one that cannot be is neither
        // downloaded nor drained for, and the updater's own install, which asks for an
        // administrator's password when the exchange is refused, is never reached
        #[cfg(target_os = "macos")]
        let bundle = match macos::own_bundle(&self.executable).and_then(|bundle| {
            macos::replaceable(&bundle)?;
            Ok(bundle)
        }) {
            Ok(bundle) => bundle,
            Err(why) => {
                self.tell_once(
                    &update.version,
                    &format!(
                        "The update to {} is available, but Marshal cannot replace itself: {why}. Nothing is downloaded or installed until this user can change the app's folder and owns the app, for example in ~/Applications, or until Marshal is installed again from the disk image.",
                        update.version
                    ),
                );
                return Checked::CannotReplace {
                    version: update.version,
                    reason: why,
                };
            }
        };
        // the check's timeout does not carry over to the download
        update.timeout = Some(DOWNLOAD_WITHIN);
        // `download` verifies the signature, and the version it names, before it returns
        let bytes = match update.download(|_, _| {}, || {}).await {
            Ok(bytes) => bytes,
            Err(error) => return after_download(&error, update.version),
        };
        Checked::Verified(Downloaded {
            update,
            bytes,
            #[cfg(target_os = "macos")]
            bundle,
        })
    }

    /// logs `line` unless `version` is the one a line was last logged for.
    #[cfg(target_os = "macos")]
    fn tell_once(&self, version: &str, line: &str) {
        let mut last = self
            .told
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if last.as_deref() != Some(version) {
            *last = Some(version.to_string());
            self.log.warn(line);
        }
    }
}

/// a failed check, for the log and, where `reason` is given, for the window.
fn failed<V>(error: &Error, reason: Option<CheckFailureReason>) -> Checked<V> {
    Checked::Failed {
        why: error.to_string(),
        reason,
    }
}

/// what a failed read of the feed says: the request did not reach it, or it answered with
/// something that is no release. Every other failure says nothing, among them an answer
/// that broke off, which reqwest reports as a decode error too, caused by the connection
/// and not by the JSON.
fn feed_failure(error: &Error) -> Option<CheckFailureReason> {
    match error {
        Error::Reqwest(error) if error.is_request() => Some(CheckFailureReason::FeedUnreachable),
        Error::Reqwest(error)
            if error.is_decode()
                && error
                    .source()
                    .is_some_and(|cause| cause.is::<serde_json::Error>()) =>
        {
            Some(CheckFailureReason::FeedContentsInvalid)
        }
        Error::Serialization(_) => Some(CheckFailureReason::FeedContentsInvalid),
        _ => None,
    }
}

/// what a failed download of the update to `version` is: a signature that does not
/// verify is a failed update, a download that did not come is a failed check, and
/// anything else is a failed check with no reason.
fn after_download<V>(error: &Error, version: String) -> Checked<V> {
    match error {
        Error::Minisign(_)
        | Error::Base64(_)
        | Error::SignatureUtf8(_)
        | Error::SignedVersionMismatch { .. }
        | Error::MissingSignedVersion => Checked::NotVerified {
            version,
            why: error.to_string(),
        },
        Error::Reqwest(_) | Error::Network(_) => {
            failed(error, Some(CheckFailureReason::DownloadFailed { version }))
        }
        _ => failed(error, None),
    }
}

impl<R: Runtime> Updater for Feed<R> {
    fn check(&self) -> Later<Checked> {
        let feed = self.clone();
        Box::pin(async move {
            feed.fetch()
                .await
                .map(|downloaded| Box::new(downloaded) as Box<dyn Verified>)
        })
    }
}

struct Downloaded {
    update: Update,
    bytes: Vec<u8>,
    /// the bundle the update replaces.
    #[cfg(target_os = "macos")]
    bundle: std::path::PathBuf,
}

impl Verified for Downloaded {
    fn version(&self) -> &str {
        &self.update.version
    }

    /// verifies the bytes again and starts `msiexec`; the plugin ends this process when
    /// the installer has started.
    #[cfg(windows)]
    fn install(self: Box<Self>) -> Result<(), InstallError> {
        self.update
            .install(&self.bytes)
            .map_err(|error| InstallError::Installer(error.to_string()))
    }

    /// checks again that the bundle can be replaced, since the drain may have lasted for
    /// hours, verifies the bytes again and exchanges the bundle with the update's, then
    /// starts a shell that opens the new bundle once this process has exited.
    #[cfg(target_os = "macos")]
    fn install(self: Box<Self>) -> Result<(), InstallError> {
        self.install_then(macos::relaunch)
    }
}

#[cfg(target_os = "macos")]
impl Downloaded {
    /// the exchange, then `relaunch` of the new bundle; each one's failure is its own error.
    fn install_then(
        &self,
        relaunch: impl FnOnce(&std::path::Path) -> Result<(), String>,
    ) -> Result<(), InstallError> {
        self.exchange().map_err(InstallError::Bundle)?;
        relaunch(&self.bundle).map_err(InstallError::Relaunch)
    }

    /// replaces the bundle with the update's, once this user is known to be able to: the
    /// updater's own exchange is the one route that asks for a password.
    fn exchange(&self) -> Result<(), String> {
        macos::replaceable(&self.bundle)?;
        self.update
            .install(&self.bytes)
            .map_err(|error| macos::install_failure(error, &self.bundle))
    }
}

#[cfg(all(test, not(feature = "rehearsal")))]
#[allow(clippy::unwrap_used)]
mod default_build {
    use super::{builds_download_allowed, committed_public_key};

    #[test]
    fn a_default_build_carries_the_committed_key_and_download_prefix() {
        let configuration: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        assert_eq!(
            Some(committed_public_key().unwrap()),
            configuration["plugins"]["updater"]["pubkey"]
                .as_str()
                .map(str::to_string)
        );
        let release = marshal_feed::release_address("1.4.0", "marshal.app.tar.gz");
        assert_eq!(
            builds_download_allowed(&tauri::Url::parse(&release).unwrap()),
            Ok(())
        );
        for refused in [
            "http://127.0.0.1:8000/marshal.app.tar.gz",
            "https://example.invalid/axross/runners/releases/download/v1.4.0/m.tar.gz",
        ] {
            assert!(builds_download_allowed(&tauri::Url::parse(refused).unwrap()).is_err());
        }
    }
}
