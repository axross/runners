use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use marshal_cli::agent::{EXECUTABLE_CHANGED, Launch};
use marshal_cli::instance::roots::Roots;
#[cfg(target_os = "macos")]
use marshal_modes::{LaunchEvent, describe_launch_event};
use marshal_modes::{Overrides, is_sign_in};
use marshal_session::{
    AppLog, Children, Ended, Handle, Library, Log, LoginItem, MAX_FILE_BYTES, MOVED_FILE,
    MarkerFile, OwnExecutable, Present, Processes, RECORD_FILE, RecordFile, Seams, Session,
    TimeSource, Updater, WallClock, may_control_agent, notices_path,
};
use marshal_tray::utc_offset_minutes;

/// the log when the app's own file cannot be made: the app still runs.
struct Discard;

impl Log for Discard {
    fn info(&self, _line: &str) {}
    fn warn(&self, _line: &str) {}
}

/// on macOS, the login item the app keeps in step with `start_at_login`, with its record
/// beside the update's; elsewhere the agent keeps the sign-in item. it reads the same raw
/// executable path and `HOME` as `may_control_agent`, without that guard's debug-only
/// `MARSHAL_TEST_ANY_LOCATION` override.
#[cfg(target_os = "macos")]
fn login_item(roots: &Roots, executable: &Path, home: Option<&Path>) -> Option<LoginItem> {
    let record = MarkerFile::new(
        roots
            .config_directory()
            .join(marshal_session::LOGIN_ITEM_RECORD_FILE),
    );
    Some(LoginItem::new(
        Arc::new(crate::login_item::MainApp),
        Arc::new(record),
        executable,
        home,
    ))
}

#[cfg(not(target_os = "macos"))]
fn login_item(_roots: &Roots, _executable: &Path, _home: Option<&Path>) -> Option<LoginItem> {
    None
}

pub(crate) struct Host {
    roots: Roots,
    executable: PathBuf,
    pub(crate) log: Arc<dyn Log>,
    pub(crate) at_login: bool,
}

impl Host {
    pub(crate) fn resolve() -> Result<Self, Box<dyn std::error::Error>> {
        // macOS exposes the launch event only while it is being delivered.
        #[cfg(target_os = "macos")]
        let launch_event = crate::login_item::launch_event();
        let roots = Roots::resolve(Overrides::from_environment().root.as_deref())?;
        let log: Arc<dyn Log> = match AppLog::open(roots.log_directory(), MAX_FILE_BYTES) {
            Ok(opened) => Arc::new(opened),
            Err(error) => {
                eprintln!("warning: the app's log cannot be written: {error}");
                Arc::new(Discard)
            }
        };
        let executable = std::env::current_exe()
            .map_err(|error| format!("the app's own executable cannot be found: {error}"))?;
        let at_login = is_sign_in(std::env::args_os());
        #[cfg(target_os = "macos")]
        let at_login = {
            log.info(&describe_launch_event(launch_event));
            at_login || launch_event.is_some_and(LaunchEvent::is_login_launch)
        };
        Ok(Self {
            roots,
            executable,
            log,
            at_login,
        })
    }

    /// the folder the app writes its own log in.
    #[cfg(feature = "tauri-shell")]
    pub(crate) fn log_folder(&self) -> PathBuf {
        self.roots.log_directory().to_path_buf()
    }

    pub(crate) fn session(
        self,
        present: Arc<dyn Present>,
        updates: impl FnOnce(
            &Arc<dyn Log>,
            &Path,
            Arc<Children>,
            bool,
        ) -> (Option<Arc<dyn Updater>>, Arc<dyn Processes>),
    ) -> (Handle, impl Future<Output = Ended> + Send + 'static) {
        let Self {
            roots,
            executable,
            log,
            ..
        } = self;
        let in_place = may_control_agent(&executable);
        if !in_place {
            log.warn(&format!(
                "Marshal runs from {}, outside Applications, so it starts no agent.",
                executable.display()
            ));
        }
        let home = std::env::var_os("HOME").map(PathBuf::from);
        let login_item = login_item(&roots, &executable, home.as_deref());
        let children = Arc::new(Children::default());
        let launcher = OwnExecutable::at(executable.clone(), Arc::clone(&log))
            .with_children(Arc::clone(&children));
        let version = env!("CARGO_PKG_VERSION");
        let time = Arc::new(WallClock::new(utc_offset_minutes));
        // every launch removes the record kept across an update; a launch of the update's
        // version within 30 minutes of it leaves the runners as they were, and any other
        // launch is fresh: the agent starts stopped and is sent `launch`
        let record = Arc::new(RecordFile::new(roots.config_directory().join(RECORD_FILE)));
        let taken = record.take(version, time.now_ms());
        match taken {
            Some(Launch::Stopped) => log
                .info("This launch follows an update from stopped runners, so they stay stopped."),
            Some(Launch::Running) => {
                log.info("This launch follows an update from running runners, so they start again.")
            }
            None => {}
        }
        let fresh = taken.is_none();
        let launch = taken.unwrap_or(Launch::Stopped);
        // the marker the last copy left if its agent ended because Marshal was moved, on the
        // Mac only; only a copy that may control an agent takes it, so one opened elsewhere
        // leaves it for that copy
        let moved = MarkerFile::new(roots.config_directory().join(MOVED_FILE));
        let after_moved = cfg!(target_os = "macos") && in_place && moved.take();
        let (updater, processes) = updates(&log, &executable, children, in_place);
        let (session, handle) = Session::new(Seams {
            dial: Library::new(roots, version),
            launcher: Arc::new(launcher),
            present,
            time,
            log: Arc::clone(&log),
            version: version.to_string(),
            agent_version: marshal_cli::agent::PACKAGE_VERSION.to_string(),
            updater,
            processes,
            record,
            launch,
            fresh,
            words: marshal_view::HOST,
            login_item,
        });
        let session = session.notices_at(notices_path(&executable, home.as_deref()));
        let session = if !in_place {
            session.outside_applications()
        } else if after_moved {
            log.info("The last agent ended because Marshal was moved, renamed or replaced.");
            session.after_moved()
        } else {
            session
        };
        (handle, async move {
            let ended = session.run().await;
            log.info(&format!("The app ends: {ended:?}."));
            if cfg!(target_os = "macos")
                && ended == Ended::AgentEnded(EXECUTABLE_CHANGED.to_string())
                && let Err(why) = moved.write()
            {
                log.warn(&format!(
                    "The next launch cannot be told why the agent ended: {why}"
                ));
            }
            ended
        })
    }
}
