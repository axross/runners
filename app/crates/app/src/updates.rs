//! connects a verified update to the session and the platform installer.

#[cfg(target_os = "macos")]
mod macos;
#[cfg(feature = "rehearsal")]
pub mod rehearsal;
#[cfg(test)]
mod support;
#[cfg(all(test, target_os = "macos"))]
mod tests;
#[cfg(test)]
mod update_failures;
#[cfg(windows)]
mod windows;

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

use marshal_session::{
    CheckFailureReason, Checked, Children, InstallError, Later, Log, Processes, Updater, Verified,
};
use tauri::{AppHandle, Runtime};
#[cfg(not(all(windows, feature = "rehearsal")))]
use tauri_plugin_updater::{Update, UpdaterExt};

use crate::update_client::{Artifact, Client, Error, Selection};

/// the updater plugin, registered in the app mode only.
#[cfg(not(all(windows, feature = "rehearsal")))]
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
    #[cfg(all(windows, feature = "rehearsal"))]
    windows::cleanup_staged();

    #[cfg(not(feature = "rehearsal"))]
    let client = Client::production;
    #[cfg(feature = "rehearsal")]
    let client = rehearsal::client;

    Feed::for_installation(app, log, executable, in_place, client)
        .map(|feed| Arc::new(feed) as Arc<dyn Updater>)
}

struct Feed<R: Runtime> {
    app: AppHandle<R>,
    log: Arc<dyn Log>,
    /// Versions already reported as unreplaceable during this launch.
    told: Arc<Mutex<BTreeSet<String>>>,
    client: Client,
    /// the file this app runs from.
    executable: std::path::PathBuf,
}

impl<R: Runtime> Clone for Feed<R> {
    fn clone(&self) -> Self {
        Self {
            app: self.app.clone(),
            log: Arc::clone(&self.log),
            told: Arc::clone(&self.told),
            client: self.client.clone(),
            executable: self.executable.clone(),
        }
    }
}

impl<R: Runtime> Feed<R> {
    fn for_installation(
        app: &AppHandle<R>,
        log: Arc<dyn Log>,
        executable: std::path::PathBuf,
        in_place: bool,
        client: impl FnOnce() -> Result<Client, String>,
    ) -> Option<Self> {
        if !in_place {
            return None;
        }
        Some(Self {
            app: app.clone(),
            log,
            told: Arc::default(),
            client: client().ok()?,
            executable,
        })
    }

    /// reads the feed and, for an update this app takes, downloads it, which verifies its
    /// signature and the version it names.
    async fn fetch(&self) -> Checked<Downloaded> {
        self.try_fetch().await.unwrap_or_else(check_failure)
    }

    /// every failure is the `Err`, never a `Checked::Failed`.
    async fn try_fetch(&self) -> Result<Checked<Downloaded>, Error> {
        let platform = tauri_plugin_updater::target()
            .ok_or_else(|| Error::Other("This platform has no update target.".to_string()))?;
        let installed = self.app.package_info().version.to_string();
        let offer = match self.client.check(&installed, &platform).await? {
            Selection::UpToDate => return Ok(Checked::UpToDate),
            Selection::NoEntry => return Ok(Checked::NoEntry),
            Selection::Available(offer) => offer,
        };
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
                    offer.version(),
                    &format!(
                        "The update to {} is available, but Marshal cannot replace itself: {why}. Nothing is downloaded or installed until this user can change the app's folder and owns the app, for example in ~/Applications, or until Marshal is installed again from the disk image.",
                        offer.version()
                    ),
                );
                return Ok(Checked::CannotReplace {
                    version: offer.version().to_string(),
                    reason: why,
                });
            }
        };
        let artifact = self.client.download(offer).await?;
        Ok(Checked::Verified(Downloaded {
            #[cfg(not(all(windows, feature = "rehearsal")))]
            update: self.installer(&artifact).map_err(Error::Other)?,
            artifact,
            #[cfg(target_os = "macos")]
            bundle,
        }))
    }

    #[cfg(not(all(windows, feature = "rehearsal")))]
    fn installer(&self, artifact: &Artifact) -> Result<Update, String> {
        let metadata = serde_json::json!({
            "version": artifact.version(),
            "platforms": {
                (artifact.platform()): { "url": artifact.url().as_str(), "signature": artifact.signature() }
            }
        });
        let builder = self.app.updater_builder().target(artifact.platform());
        #[cfg(target_os = "macos")]
        let builder = builder.executable_path(&self.executable);
        builder
            .build()
            .and_then(|updater| updater.restore_update(metadata))
            .map_err(|error| error.to_string())?
            .ok_or_else(|| "The verified update is no longer newer than this app.".to_string())
    }

    /// Logs the first refusal for each version.
    #[cfg(target_os = "macos")]
    fn tell_once(&self, version: &str, line: &str) {
        let mut told = self
            .told
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if told.insert(version.to_owned()) {
            self.log.warn(line);
        }
    }
}

fn check_failure(error: Error) -> Checked<Downloaded> {
    let (why, reason) = match error {
        Error::Other(why) => (why, None),
        Error::Unreachable(why) => (why, Some(CheckFailureReason::FeedUnreachable)),
        Error::Contents(why) => (why, Some(CheckFailureReason::FeedContentsInvalid)),
        Error::Address(why) => (why, Some(CheckFailureReason::DownloadAddressRefused)),
        Error::Download { version, why } => {
            (why, Some(CheckFailureReason::DownloadFailed { version }))
        }
        Error::Verification { version, refusal } => {
            return Checked::NotVerified {
                version,
                why: refusal.to_string(),
            };
        }
    };
    Checked::Failed { why, reason }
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
    #[cfg(not(all(windows, feature = "rehearsal")))]
    update: Update,
    artifact: Artifact,
    /// the bundle the update replaces.
    #[cfg(target_os = "macos")]
    bundle: std::path::PathBuf,
}

impl Verified for Downloaded {
    fn version(&self) -> &str {
        self.artifact.version()
    }

    /// verifies the bytes again and starts `msiexec`; the plugin ends this process when
    /// the installer has started.
    #[cfg(all(windows, not(feature = "rehearsal")))]
    fn install(self: Box<Self>) -> Result<(), InstallError> {
        self.update
            .install(self.artifact.bytes())
            .map_err(|error| InstallError::Installer(error.to_string()))
    }

    #[cfg(all(windows, feature = "rehearsal"))]
    fn install(self: Box<Self>) -> Result<(), InstallError> {
        windows::install(&self.artifact).map_err(InstallError::Installer)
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
            .install(self.artifact.bytes())
            .map_err(|error| macos::install_failure(error, &self.bundle))
    }
}
