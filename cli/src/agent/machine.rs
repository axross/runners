//! the resident agent: the state it is in, and what each request, each failure of
//! the runtime core and a changed executable do to it, as `docs/marshal-cli/resident-agent.md`
//! describes; one task owns the state, so a request that arrives during a transition
//! is answered at once: `status` tells the truth, a stop is taken, and anything
//! that would start another transition is `busy`.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::future::{Future, pending};
use std::pin::{Pin, pin};
use std::sync::Arc;
use std::time::{Duration, SystemTime};

use serde_json::json;
use tokio::sync::{mpsc, oneshot, watch};
use tokio::time::{Instant, MissedTickBehavior, interval, sleep_until, timeout};

use crate::build::{GoldenVmOutcome, GoldenVmProgress};
use crate::checkout;
use crate::edit::CONFIG_FILE_NAME;
use crate::host_config::{
    FileStatus, Loaded, Migration, MigrationFailure, Origin, StandardChecks, load_at_start,
    load_at_start_all,
};
use crate::instance::lifecycle::{
    CatchPanic, CoreFailure, Ending, Monitor, NoMonitor, StopReason as SignalStop, StopTimes,
};
use crate::instance::restart::{RestartPolicy, Verdict};
use crate::instance::resume::Resume;
use crate::instance::steps::{self, Steps};
use crate::lifecycle_settings::Current;
use crate::macos::count::ConfiguredPool;
use crate::macos::network::NetworkReading;
use crate::profile::Profile;
use crate::runtime::backend::Backend;
use crate::runtime::board::{Board, PoolState, SlotState};
use crate::runtime::clock::Clock;
use crate::runtime::image::check_image;
use crate::runtime::log::Log;
use crate::runtime::pool::image_name;
use crate::runtime::registration::{HttpLimits, Registrar};
use crate::runtime::scrub::scrub_error_text;
use crate::runtime::secret::Secret;
use crate::runtime::worker::sleep_or_stop;
use crate::token_store::TokenKey;
use crate::validate::{CheckoutRule, Plan};
use crate::windows_host::run_key::{SignIn, SignInItem};

use super::api::{ApiError, ApiResult, Call, Method};
use super::builder::ImageBuilder;
use super::core::{AgentCore, ApplyOrder};
use super::on_demand::{SessionRecovery, View as ListenerView};
use super::snapshot::{BuildInfo, GoldenVmBuild, MAX_SNAPSHOT_BYTES, Snapshot};
use super::state::{Action, Drain, Inner, Phase, Reason};
use super::tokens::StoreTokens;
use super::view::{View, migration_failure_text, millis};
use super::wire::{ENDING_UPDATE, ErrorCode, RUNNERS_RUNNING, UpdateEnding};

mod configure;
mod lifecycle;

use configure::{Mode, Request};
use lifecycle::settings_of;
pub use lifecycle::{NOT_STARTED_AT_LAUNCH, RESUME_NO_GATEWAY, RESUME_WAITING};

/// the reason the agent ends when asked to by a client.
pub const QUIT: &str = "quit";

/// the reason it ends when the file it started from has changed.
pub const EXECUTABLE_CHANGED: &str = "executable_changed";

/// the reason it ends for an update.
pub const UPDATE: &str = ENDING_UPDATE;

/// how long a drain for an update waits for busy runners before it stops them.
pub const DRAIN_BOUND: Duration = Duration::from_secs(6 * 60 * 60);

/// how often the snapshot is read again for subscribers, the coalescing time of an
/// event; nothing is collected while no one subscribes.
const REFRESH_EVERY: Duration = Duration::from_millis(250);

/// whether the agent runs the pools at once or waits to be told.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Launch {
    Running,
    Stopped,
}

/// what the agent was started with.
#[derive(Debug, Clone)]
pub struct Settings {
    pub version: String,
    /// the folder of `config.toml`, and of the `config.json` a migration reads.
    pub config_folder: std::path::PathBuf,
    /// the rules the configuration is checked under, those of the host.
    pub profile: Profile,
    pub times: StopTimes,
    pub launch: Launch,
    /// how long a drain for an update waits for busy runners; [`DRAIN_BOUND`].
    pub drain_bound: Duration,
}

/// how the agent ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ended {
    /// [`QUIT`], [`EXECUTABLE_CHANGED`] or [`UPDATE`].
    pub reason: &'static str,
    /// the version the agent ended for and whether its runners were stopped by you,
    /// when it ended for an update.
    pub update: Option<UpdateEnding>,
    /// whether every removal of ordinary containers in the agent's life succeeded.
    pub containers_removed: bool,
    /// the diagnostic containers the backend still retains, which the next start
    /// finalises.
    pub kept: Vec<String>,
}

type Requests = mpsc::UnboundedReceiver<Call>;
type Reply = oneshot::Sender<ApiResult>;

enum Next {
    Resume(Option<Reply>),
    Run(Plan),
    Idle,
    Build(Reply),
    Exit,
}

/// what is left of a call for the handler of a phase.
enum Routed {
    /// the call is answered.
    Answered,
    /// the method begins a transition, and the reply waits for it.
    Begin(Method, Reply),
    /// the method stops what runs; the reply waits for the stop.
    Stop(Reply),
    /// the method ends the agent, and the exit is set; the reply waits for the stop.
    Quit(Reply),
    /// a change of the configuration while the runners run, which may check an image
    /// before it is answered.
    Configure(Request, bool, Reply),
}

enum CycleEnd {
    StopRequested,
    /// a drain for an update left the core nothing to run.
    Drained,
    LimitReached,
    NothingToRun,
    ImageRefused(String),
}

enum Reloaded {
    Run(Plan),
    Stopped(Reason),
}

fn ticker() -> tokio::time::Interval {
    let mut ticker = interval(REFRESH_EVERY);
    ticker.set_missed_tick_behavior(MissedTickBehavior::Delay);
    ticker
}

const BUILDING: &str = "building";
const READY: &str = "ready";
const FAILED: &str = "failed";
const CANCELLED: &str = "cancelled";
const NOT_STARTED: &str = "not_started";

/// a golden VM's build as the snapshot words it, its error scrubbed as the build's is.
fn golden_vm_build(progress: &GoldenVmProgress) -> GoldenVmBuild {
    let (outcome, message) = match &progress.outcome {
        GoldenVmOutcome::Building => (BUILDING, None),
        GoldenVmOutcome::Built => (READY, None),
        GoldenVmOutcome::Failed(error) => (FAILED, Some(scrub_error_text(error, ""))),
        GoldenVmOutcome::Cancelled => (CANCELLED, None),
        GoldenVmOutcome::NotStarted => (NOT_STARTED, None),
    };
    GoldenVmBuild {
        name: progress.name.clone(),
        outcome: outcome.to_string(),
        message,
    }
}

/// ends the golden VMs a finished build left `building`, as when the exit deadline
/// abandoned it: after a stop the first one was the one being built and any later one
/// never started, and after a failure each failed with the build's own message.
fn settle_golden_vms(golden_vms: &mut [GoldenVmBuild], word: &str, message: Option<&str>) {
    let mut open = golden_vms
        .iter_mut()
        .filter(|golden| golden.outcome == BUILDING);
    match word {
        CANCELLED => {
            if let Some(first) = open.next() {
                first.outcome = CANCELLED.to_string();
            }
            for golden in open {
                golden.outcome = NOT_STARTED.to_string();
            }
        }
        FAILED => {
            for golden in open {
                golden.outcome = FAILED.to_string();
                golden.message = message.map(str::to_string);
            }
        }
        _ => {}
    }
}

fn refused(message: impl Into<String>) -> ApiResult {
    Err(ApiError::new(ErrorCode::Refused, message))
}

pub struct Agent<'a, B, K, R, D, M = NoMonitor> {
    settings: Settings,
    backend: &'a B,
    clock: &'a K,
    registrar: &'a R,
    builder: &'a D,
    tokens: &'a StoreTokens,
    log: &'a dyn Log,
    monitor: &'a M,
    in_effect: &'a Current,
    sign_in: Option<&'a dyn SignInItem>,
    /// what the latest write, removal or read of the sign-in item found.
    sign_in_state: RefCell<Option<SignIn>>,
    /// the resume after a signal stop, and the count of automatic resumes.
    resume: RefCell<Resume>,
    /// what the latest signal stop did to the resume, for the snapshot: the state and
    /// the stop's code, until the resume fires or is cancelled.
    resume_note: Cell<Option<(&'static str, &'static str)>>,
    /// the revision of `config.toml` as the agent last read or wrote it, which
    /// `lifecycle_set` refuses a file changed since.
    read_revision: RefCell<Option<String>>,
    /// true while an edit or a reload waits for the check of a new image, when
    /// `lifecycle_set` is refused as busy.
    checking_image: Cell<bool>,
    board: Board,
    scale_set_client: Result<crate::scaleset::Client, crate::scaleset::Error>,
    listeners: watch::Sender<BTreeMap<String, ListenerView>>,
    session_recovery: RefCell<SessionRecovery>,
    inner: RefCell<Inner>,
    /// the containers a stop could not remove.
    left: RefCell<Vec<String>>,
    snapshots: watch::Sender<Arc<Snapshot>>,
    executable: watch::Receiver<bool>,
    policy: RefCell<RestartPolicy>,
    exit: Cell<Option<&'static str>>,
    containers_removed: Cell<bool>,
    force: watch::Sender<bool>,
    /// whether the pools of the latest start are admitted and prepared.
    admitted: watch::Sender<bool>,
    /// true while the agent drains for an update.
    drain: watch::Sender<bool>,
    /// what `ending` says when the agent ends for an update.
    update: RefCell<Option<UpdateEnding>>,
    /// set when a stop all arrives during a drain's last steps, so the update keeps it.
    stopped_in_drain: Cell<bool>,
    /// set when a stop all arrives while stopping, so a signal's stop becomes one by
    /// you and arms no resume.
    stop_asked: Cell<bool>,
    /// set once a drain's last steps have begun, after which a closed requester no
    /// longer cancels it.
    drain_ending: Cell<bool>,
    /// sends an apply to the core that runs now, `None` while none runs.
    orders: RefCell<Option<mpsc::UnboundedSender<ApplyOrder>>>,
    /// how the core's latest apply ended; see [`AgentCore::applied`].
    applied: watch::Sender<Option<String>>,
}

/// a drain for an update, as the running phase keeps it.
struct Draining {
    version: String,
    deadline: Instant,
    /// closes when the connection that asked for the drain closes.
    requester: Option<oneshot::Receiver<()>>,
}

/// returns when the connection that asked for the drain has closed; never without a
/// drain, or for a drain whose requester cannot close.
async fn requester_closed(draining: &mut Option<Draining>) {
    match draining
        .as_mut()
        .and_then(|draining| draining.requester.as_mut())
    {
        Some(requester) => {
            let _ = requester.await;
        }
        None => pending().await,
    }
}

async fn drain_deadline(deadline: Option<Instant>) {
    match deadline {
        Some(deadline) => sleep_until(deadline).await,
        None => pending().await,
    }
}

/// what the agent works with besides its settings.
pub struct Seams<'a, B, K, R, D, M = NoMonitor> {
    pub backend: &'a B,
    pub clock: &'a K,
    pub registrar: &'a R,
    pub builder: &'a D,
    pub tokens: &'a StoreTokens,
    pub log: &'a dyn Log,
    /// the signals that stop every runner, and the keep-awake hold; it holds while
    /// the agent runs, resumes, stops or builds, and releases in stopped.
    pub monitor: &'a M,
    /// the settings in effect, which the agent sets from each configuration it reads.
    pub in_effect: &'a Current,
    /// the sign-in item kept in step with `start_at_login`; `None` on a host that has
    /// none.
    pub sign_in: Option<&'a dyn SignInItem>,
    /// receives the snapshot after each change.
    pub snapshots: watch::Sender<Arc<Snapshot>>,
    /// turns true when the executable has changed.
    pub executable: watch::Receiver<bool>,
}

/// the reason a signal leaves the agent stopped with.
fn signal_reason(stop: SignalStop) -> Reason {
    match stop {
        SignalStop::Slept if cfg!(windows) => {
            Reason::new(Reason::SLEPT, "Windows slept, so every runner was stopped")
        }
        SignalStop::Slept => Reason::new(Reason::SLEPT, stop.to_string()),
        SignalStop::NetworkChanged(change) => Reason::new(Reason::NETWORK_CHANGED, change.reason()),
        // a monitor stops only for a sleep or a network change; the others are the
        // instance's own
        SignalStop::RestartLimit => Reason::new(Reason::RESTART_LIMIT, stop.to_string()),
        SignalStop::Image(_) => Reason::new(Reason::IMAGE_UNUSABLE, stop.to_string()),
        SignalStop::InvalidConfiguration(_) | SignalStop::Prerequisite(_) => {
            Reason::new(Reason::INVALID_CONFIGURATION, stop.to_string())
        }
    }
}

impl<'a, B: Backend, K: Clock, R: Registrar, D: ImageBuilder, M: Monitor> Agent<'a, B, K, R, D, M> {
    #[must_use]
    pub fn new(settings: Settings, seams: Seams<'a, B, K, R, D, M>) -> Self {
        let phase = match settings.launch {
            Launch::Running => Phase::Resuming,
            Launch::Stopped => Phase::Stopped(Reason::by_you()),
        };
        let agent = Self {
            settings,
            backend: seams.backend,
            clock: seams.clock,
            registrar: seams.registrar,
            builder: seams.builder,
            tokens: seams.tokens,
            log: seams.log,
            monitor: seams.monitor,
            in_effect: seams.in_effect,
            sign_in: seams.sign_in,
            sign_in_state: RefCell::new(None),
            resume: RefCell::new(Resume::new()),
            resume_note: Cell::new(None),
            read_revision: RefCell::new(None),
            checking_image: Cell::new(false),
            board: Board::default(),
            scale_set_client: crate::scaleset::Client::new(
                seams.registrar.base_override(),
                HttpLimits::default(),
            ),
            listeners: watch::Sender::new(BTreeMap::new()),
            session_recovery: RefCell::new(BTreeMap::new()),
            inner: RefCell::new(Inner::new(phase)),
            left: RefCell::new(Vec::new()),
            snapshots: seams.snapshots,
            executable: seams.executable,
            policy: RefCell::new(RestartPolicy::default()),
            exit: Cell::new(None),
            containers_removed: Cell::new(true),
            force: watch::Sender::new(false),
            orders: RefCell::new(None),
            applied: watch::Sender::new(None),
            admitted: watch::Sender::new(false),
            drain: watch::Sender::new(false),
            update: RefCell::new(None),
            stopped_in_drain: Cell::new(false),
            stop_asked: Cell::new(false),
            drain_ending: Cell::new(false),
        };
        agent.publish();
        agent
    }

    pub(crate) fn listeners(&self) -> watch::Receiver<BTreeMap<String, ListenerView>> {
        self.listeners.subscribe()
    }

    /// runs the agent until it is asked to end, answering every call that reaches
    /// `requests`; the monitor keeps the keep-awake hold in order all the while.
    pub async fn run(&self, requests: &mut Requests) -> Ended {
        tokio::select! {
            ended = self.run_phases(requests) => ended,
            never = self.monitor.maintain() => match never {},
        }
    }

    async fn run_phases(&self, requests: &mut Requests) -> Ended {
        let mut next = match self.settings.launch {
            Launch::Running => Next::Resume(None),
            Launch::Stopped => {
                // the pools are listed stopped; a configuration that cannot be read
                // is named in the snapshot
                let _ = self.read_configuration();
                self.publish();
                Next::Idle
            }
        };
        loop {
            next = match next {
                Next::Resume(reply) => self.resume(requests, reply).await,
                Next::Run(plan) => self.running(&plan, requests).await,
                Next::Idle => self.stopped(requests).await,
                Next::Build(reply) => self.building(requests, reply).await,
                Next::Exit => {
                    let reason = self.exit.get().unwrap_or(QUIT);
                    return Ended {
                        reason,
                        update: if reason == UPDATE {
                            self.update.borrow().clone()
                        } else {
                            None
                        },
                        containers_removed: self.containers_removed.get(),
                        kept: self.backend.retained().names(),
                    };
                }
            };
        }
    }

    fn set_phase(&self, phase: Phase) {
        if phase.holds_keep_awake() {
            self.monitor.hold();
        } else {
            self.monitor.release();
        }
        {
            let mut inner = self.inner.borrow_mut();
            inner.phase = phase;
            inner.since = SystemTime::now();
        }
        self.publish();
    }

    fn phase_name(&self) -> &'static str {
        self.inner.borrow().phase.name()
    }

    /// the snapshot as the agent is now, cut to the message limit.
    fn snapshot(&self) -> Snapshot {
        let lifecycle = self.lifecycle_info();
        let mut inner = self.inner.borrow_mut();
        if let Some(image) = self.board.image_record() {
            inner.image = Some(image);
        }
        // copied as it is, so a record the board forgot leaves the snapshot too
        inner.macos_golden = self.board.macos_golden();
        let left = self.left.borrow();
        let path = self.config_path().display().to_string();
        let mut snapshot = View {
            version: &self.settings.version,
            inner: &inner,
            config_path: &path,
            board: &self.board,
            retained: self.backend.retained(),
            tokens: self.tokens,
            listeners: &self.listeners.borrow(),
            left: &left,
            now: self.clock.now(),
        }
        .snapshot();
        snapshot.lifecycle = lifecycle;
        snapshot.fit(MAX_SNAPSHOT_BYTES);
        snapshot
    }

    /// hands subscribers the snapshot when it differs from the last.
    fn publish(&self) {
        let snapshot = Arc::new(self.snapshot());
        self.snapshots.send_if_modified(|held| {
            if **held == *snapshot {
                false
            } else {
                *held = snapshot;
                true
            }
        });
    }

    /// whether anyone subscribes: the channel holds one receiver, and each
    /// subscription another.
    fn watched(&self) -> bool {
        self.snapshots.receiver_count() > 1
    }

    /// publishes on a tick when someone subscribes. `select!` reads a branch
    /// precondition once, so the check cannot sit on the tick's branch: a
    /// subscriber that arrives while the loop waits would never be served.
    fn refresh(&self) {
        if self.watched() {
            self.publish();
        }
    }

    /// returns when the executable has changed, once, and sets the exit.
    async fn exit_asked(&self) {
        if self.exit.get().is_some() {
            return pending().await;
        }
        let mut changed = self.executable.clone();
        if changed.wait_for(|changed| *changed).await.is_err() {
            return pending().await;
        }
        self.log
            .warn("The executable this agent started from has changed, so the agent ends.");
        self.exit.set(Some(EXECUTABLE_CHANGED));
    }

    /// answers a method that needs no particular state, or gives it back.
    fn simple(&self, method: Method) -> Result<ApiResult, Method> {
        match method {
            Method::Status => Ok(Ok(self.snapshot_value())),
            Method::TokenSet { key, token } => {
                Ok(self.token_change(&key, Some(&token), "repository"))
            }
            Method::ConfigRead => Ok(Ok(self.config_read())),
            Method::LifecycleSet { setting, value } => Ok(self.lifecycle_set(setting, value)),
            Method::TokenRemove { key } => Ok(self.token_change(&key, None, "repository")),
            Method::OrganizationTokenSet { key, token } => {
                Ok(self.token_change(&key, Some(&token), "organization"))
            }
            Method::OrganizationTokenRemove { key } => {
                Ok(self.token_change(&key, None, "organization"))
            }
            other => Err(other),
        }
    }

    /// saves `token` under `key`, or removes the key's token when it is `None`, and
    /// answers with the key under `field`.
    fn token_change(&self, key: &TokenKey, token: Option<&Secret>, field: &str) -> ApiResult {
        let (outcome, past) = match token {
            Some(token) => {
                self.log.mask(token);
                (self.tokens.set(key, token), "saved")
            }
            None => (self.tokens.remove(key), "removed"),
        };
        match outcome {
            Ok(()) => {
                self.publish();
                Ok(json!({ field: key.as_str() }))
            }
            Err(error) => Err(ApiError::store_failed(past, &error)),
        }
    }

    fn snapshot_value(&self) -> serde_json::Value {
        serde_json::to_value(self.snapshot()).unwrap_or(serde_json::Value::Null)
    }

    fn busy(&self) -> ApiResult {
        Err(ApiError::new(
            ErrorCode::Busy,
            format!("the agent is {}", self.phase_name()),
        ))
    }

    fn state_result(&self) -> serde_json::Value {
        json!({ "state": self.phase_name() })
    }

    fn config_path(&self) -> std::path::PathBuf {
        self.settings.config_folder.join(CONFIG_FILE_NAME)
    }

    /// loads the configuration into the agent's record; the reason is why none is in
    /// use.
    fn read_configuration(&self) -> Result<Plan, Reason> {
        let result = self.read_configuration_file();
        // the read replaced what the snapshot shows, so subscribers are told now, even
        // when what follows refuses the request that asked for it
        self.publish();
        result
    }

    /// the first load is the agent's start, which migrates `config.json` when only it
    /// exists; each later one is a Start all's, which keeps the configuration in use
    /// when the file has problems or is gone.
    fn read_configuration_file(&self) -> Result<Plan, Reason> {
        let folder = &self.settings.config_folder;
        // the configuration lives outside any checkout, so the rule is applied from each
        // diagnostic directory's own place too
        let above = checkout::find(&self.config_path());
        let checks = StandardChecks {
            rule: CheckoutRule::AboveAndAtSink(above.as_deref()),
        };
        let profile = self.settings.profile;
        // read before the load, so a file that changes meanwhile counts as changed;
        // a file the load writes, migrating `config.json`, is read after it
        let read_now = || {
            std::fs::read(self.config_path())
                .ok()
                .map(|bytes| configure::revision(&bytes))
        };
        let read = read_now();
        let previous = self.inner.borrow_mut().loaded.take();
        let loaded = match &previous {
            None => load_at_start(folder, profile, self.clock, &checks),
            Some(previous) => load_at_start_all(folder, profile, self.clock, &checks, previous),
        };
        self.log_load(&loaded);
        *self.read_revision.borrow_mut() = read.or_else(read_now);
        // a kept last-valid configuration predates any `lifecycle_set` since, so only a
        // configuration read now sets what is in effect
        if let Some(in_use) = loaded
            .in_use
            .as_ref()
            .filter(|in_use| in_use.origin != Origin::LastValid)
        {
            // `config.json`, used after a failed migration, has no table
            self.take_settings(settings_of(&in_use.plan));
        } else if loaded.in_use.is_some() {
            // the settings in effect stay, and the sign-in item is still put in step
            self.sync_sign_in();
        }
        let outcome = match &loaded.in_use {
            Some(in_use) => Ok(in_use.plan.clone()),
            None => Err(self.none_in_use(&loaded)),
        };
        self.inner.borrow_mut().loaded = Some(loaded);
        if let Ok(plan) = &outcome {
            self.refresh_tokens(plan);
        }
        outcome
    }

    /// records in the log a migration, and a configuration in use that is not the
    /// file's.
    fn log_load(&self, loaded: &Loaded) {
        match &loaded.migration {
            Migration::Migrated { .. } => self
                .log
                .info("Migrated config.json to config.toml; config.json is no longer read."),
            Migration::Failed(failure @ MigrationFailure::JsonRejected(_)) => self
                .log
                .warn(&format!("{}.", migration_failure_text(failure))),
            Migration::Failed(failure) => self.log.warn(&format!(
                "{}; the configuration of config.json is used for this run.",
                scrub_error_text(&migration_failure_text(failure), "")
            )),
            Migration::None | Migration::Pending => {}
        }
        match &loaded.in_use {
            Some(in_use) if in_use.origin == Origin::LastValid => self.log.warn(
                "config.toml is not usable, so the configuration read from it earlier stays in use.",
            ),
            Some(in_use) if in_use.origin == Origin::Json && loaded.file != FileStatus::Missing => {
                self.log.warn(
                    "config.toml is not usable, so the configuration of config.json stays in use.",
                );
            }
            _ => {}
        }
    }

    /// why no configuration is in use after `loaded`.
    fn none_in_use(&self, loaded: &Loaded) -> Reason {
        let problems = || scrub_error_text(&loaded.problems.join("; "), "");
        match (&loaded.migration, loaded.file) {
            (Migration::Failed(failure @ MigrationFailure::JsonRejected(problems)), _) => {
                Reason::new(
                    Reason::INVALID_CONFIGURATION,
                    format!(
                        "{}: {}",
                        migration_failure_text(failure),
                        scrub_error_text(&problems.join("; "), "")
                    ),
                )
            }
            (migration, FileStatus::Missing) => {
                let mut message = format!(
                    "there is no configuration at {}",
                    self.config_path().display()
                );
                if *migration == Migration::Pending {
                    message.push_str(
                        "; Marshal migrates config.json when it next starts: quit Marshal and \
                         launch it again",
                    );
                }
                Reason::new(Reason::NO_CONFIGURATION, message)
            }
            _ => Reason::new(
                Reason::INVALID_CONFIGURATION,
                format!("config.toml is not valid: {}", problems()),
            ),
        }
    }

    /// refreshes presence only; a registration still reads its secret from the store.
    fn refresh_tokens(&self, plan: &Plan) {
        // a key shared by several pools is read once, with its re-reads, per check
        let keys: BTreeSet<TokenKey> = plan
            .entries
            .iter()
            .map(|entry| TokenKey::for_pool(&entry.target))
            .chain(
                self.listeners
                    .borrow()
                    .values()
                    .map(|view| TokenKey::for_pool(&view.target())),
            )
            .collect();
        self.tokens.refresh(&keys, self.log);
    }

    fn core(&self) -> AgentCore<'_, B, K, R> {
        AgentCore {
            backend: self.backend,
            clock: self.clock,
            registrar: self.registrar,
            tokens: self.tokens,
            log: self.log,
            board: &self.board,
            admitted: &self.admitted,
            drain: &self.drain,
            times: self.settings.times,
            steps: self.steps(),
            applied: &self.applied,
            client: &self.scale_set_client,
            listeners: &self.listeners,
            session_recovery: &self.session_recovery,
            host: self.settings.profile.name(),
        }
    }

    fn steps(&self) -> Steps<'_, B> {
        Steps {
            backend: self.backend,
            log: self.log,
            times: self.settings.times,
            force: &self.force,
            containers_removed: &self.containers_removed,
            left: Some(&self.left),
        }
    }

    async fn container_steps(&self, containers: Vec<String>) {
        steps::container_steps(&self.steps(), containers).await;
    }

    /// keeps why each pool was skipped, and empties the board.
    fn capture_skips(&self) {
        let skips = self
            .board
            .pool_rows()
            .into_iter()
            .filter_map(|row| match row.state {
                PoolState::Skipped(reason) => Some((row.name, reason)),
                _ => None,
            })
            .collect();
        self.inner.borrow_mut().skips = skips;
        self.inner.borrow_mut().leaving.clear();
        self.board.clear();
    }

    /// the state after a stop: ended when an end was asked for, and otherwise stopped
    /// for `reason`.
    fn after_stop(&self, reason: Reason) -> Next {
        if self.exit.get().is_some() {
            self.set_phase(Phase::Quitting);
            Next::Exit
        } else {
            self.set_phase(Phase::Stopped(reason));
            Next::Idle
        }
    }

    async fn stopped(&self, requests: &mut Requests) -> Next {
        // the network check a pending resume waits on, kept across calls so a call does
        // not put the check off
        let mut reading: Option<Pin<Box<dyn Future<Output = NetworkReading> + '_>>> = None;
        loop {
            if !self.resume_pending() {
                reading = None;
            } else if reading.is_none() {
                reading = Some(Box::pin(self.monitor.next_reading()));
            }
            tokio::select! {
                biased;
                () = self.exit_asked() => {
                    self.set_phase(Phase::Quitting);
                    return Next::Exit;
                }
                call = requests.recv() => {
                    let Some(call) = call else {
                        self.requests_closed();
                        return Next::Exit;
                    };
                    match self.route(call) {
                        Routed::Answered => {}
                        Routed::Begin(Method::DrainForUpdate { version, .. }, reply) => {
                            return self.end_stopped_for_update(version, reply);
                        }
                        Routed::Begin(Method::Build, reply) => return Next::Build(reply),
                        Routed::Begin(Method::Launch, reply) if !self.starts_at_launch() => {
                            self.log.info(
                                "The runners were not started at launch, as start_runners_on_launch is off.",
                            );
                            let reason = Reason::new(Reason::BY_YOU, NOT_STARTED_AT_LAUNCH);
                            self.set_phase(Phase::Stopped(reason.clone()));
                            let _ = reply.send(Ok(
                                json!({ "state": "stopped", "reason": reason.wire() }),
                            ));
                        }
                        Routed::Begin(_, reply) => return Next::Resume(Some(reply)),
                        Routed::Quit(reply) => {
                            self.set_phase(Phase::Quitting);
                            self.reply_state(reply);
                            return Next::Exit;
                        }
                        Routed::Stop(reply) => self.reply_state(reply),
                        Routed::Configure(_, _, reply) => {
                            let _ = reply.send(self.busy());
                        }
                    }
                }
                read = async {
                    match reading.as_mut() {
                        Some(read) => read.await,
                        None => pending().await,
                    }
                } => {
                    reading = None;
                    if self.observe_resume(&read) {
                        return Next::Resume(None);
                    }
                }
            }
        }
    }

    /// reads the configuration again and checks the image, answering `reply` with
    /// where that left the agent.
    async fn resume(&self, requests: &mut Requests, reply: Option<Reply>) -> Next {
        self.policy.borrow_mut().clear();
        self.set_phase(Phase::Resuming);
        self.log.info("Resuming: reading the configuration again.");
        let (next, result) = match self.serve(requests, true, self.reload()).await {
            None => {
                let next = self.after_stop(Reason::by_you());
                (next, json!({ "state": self.phase_name() }))
            }
            Some(Reloaded::Run(plan)) => (Next::Run(plan), json!({ "state": "resuming" })),
            Some(Reloaded::Stopped(reason)) => {
                self.log
                    .warn(&format!("The agent is stopped: {}.", reason.message));
                let value = json!({ "state": "stopped", "reason": reason.wire() });
                self.set_phase(Phase::Stopped(reason));
                (Next::Idle, value)
            }
        };
        if let Some(reply) = reply {
            let _ = reply.send(Ok(result));
        }
        next
    }

    async fn reload(&self) -> Reloaded {
        let plan = match self.read_configuration() {
            Ok(plan) => plan,
            Err(reason) => return Reloaded::Stopped(reason),
        };
        let image = image_name(&plan);
        let check = check_image(self.backend, &self.board, image).await;
        match check.refusal(image) {
            Some(refusal) => Reloaded::Stopped(Reason::new(Reason::IMAGE_UNUSABLE, refusal)),
            None => Reloaded::Run(plan),
        }
    }

    async fn running(&self, plan: &Plan, requests: &mut Requests) -> Next {
        self.inner.borrow_mut().skips.clear();
        // the agent is resuming until the core has admitted and prepared the pools
        self.admitted.send_replace(false);
        let mut admitted = self.admitted.subscribe();
        let mut resuming = true;
        self.backend
            .retained()
            .retain_unmanaged(|pool| plan.entries.iter().any(|entry| entry.name == pool));
        let (stop, stop_receiver) = watch::channel(false);
        // the sleep baseline and the primary network's record start afresh each run
        self.monitor.begin();
        let mut watching = pin!(self.monitor.watch());
        let mut cycle = Box::pin(self.core_cycle(plan, stop_receiver));
        let mut ticker = ticker();
        let mut draining: Option<Draining> = None;
        let mut applied = self.applied.subscribe();
        // the change that checks its image, which one connection's call waits for
        let mut configuring: Option<Pin<Box<dyn Future<Output = ()> + '_>>> = None;
        loop {
            let deadline = draining.as_ref().map(|drain| drain.deadline);
            tokio::select! {
                biased;
                () = self.exit_asked() => {
                    self.abandon_drain();
                    self.wind_down(&stop, cycle, requests).await;
                    return self.after_stop(Reason::by_you());
                }
                end = &mut cycle => {
                    if matches!(end, CycleEnd::Drained) && draining.is_none() {
                        // the drain was cancelled while the core ended for it, so the
                        // runners run again
                        self.log.info("The drain was cancelled as the runtime core ended, so it starts again.");
                        cycle = Box::pin(self.core_cycle(plan, stop.subscribe()));
                        continue;
                    }
                    if let Some(drain) = &draining {
                        // nothing runs any more; the retained diagnostic containers are
                        // finalised as a stop does
                        self.capture_skips();
                        let containers = self.backend.running_containers();
                        self.serve(requests, false, self.container_steps(containers)).await;
                        return self.end_for_update(&drain.version, RUNNERS_RUNNING);
                    }
                    return self.cycle_ended(end);
                }
                signal = &mut watching => {
                    let reason = signal_reason(signal);
                    self.log.warn(&format!("The agent is stopping: {}.", reason.message));
                    self.stop_asked.set(false);
                    self.wind_down(&stop, cycle, requests).await;
                    // a signal during a drain still ends the agent for the update, and
                    // the update keeps the signal's stop
                    if let Some(drain) = draining.take() {
                        return self.end_for_update(&drain.version, reason.code);
                    }
                    // a stop all during the wind-down is the user's stop, which never
                    // resumes
                    let reason = if self.stop_asked.get() {
                        Reason::by_you()
                    } else {
                        self.arm_resume(reason)
                    };
                    return self.after_stop(reason);
                }
                () = drain_deadline(deadline) => {
                    if let Some(drain) = draining.take() {
                        self.log.warn(&format!(
                            "The drain for the update to {} reached its bound of {} s, so the remaining runners are stopped.",
                            drain.version,
                            self.settings.drain_bound.as_secs()
                        ));
                        self.wind_down(&stop, cycle, requests).await;
                        return self.end_for_update(&drain.version, RUNNERS_RUNNING);
                    }
                }
                () = requester_closed(&mut draining) => {
                    if self.drain_ending.get() {
                        // the last steps have begun, so the drain goes on to its end
                        if let Some(drain) = draining.as_mut() {
                            drain.requester = None;
                        }
                    } else if let Some(drain) = draining.take() {
                        self.log.info(&format!(
                            "The connection that asked for the drain for the update to {} closed, so the drain is cancelled and the runners register again.",
                            drain.version
                        ));
                        self.inner.borrow_mut().drain = None;
                        self.drain.send_replace(false);
                        self.publish();
                    }
                }
                () = async {
                    match configuring.as_mut() {
                        Some(change) => change.await,
                        None => pending().await,
                    }
                } => configuring = None,
                Ok(()) = applied.changed() => {
                    let failure = applied.borrow_and_update().clone();
                    self.apply_ended(failure);
                }
                _ = admitted.wait_for(|admitted| *admitted), if resuming => {
                    resuming = false;
                    // the pools are prepared, which removed the stale containers that
                    // could be, so what an earlier stop could not remove is stale now
                    self.left.borrow_mut().clear();
                    self.set_phase(Phase::Running);
                }
                _ = ticker.tick() => {
                    if let Some(drain) = &draining
                        && self.drain_progress()
                    {
                        self.log.info(&format!(
                            "No runner is busy any more, so the agent ends for the update to {}.",
                            drain.version
                        ));
                        let version = drain.version.clone();
                        self.wind_down(&stop, cycle, requests).await;
                        return self.end_for_update(&version, RUNNERS_RUNNING);
                    }
                    self.refresh();
                }
                call = requests.recv() => {
                    let Some(call) = call else {
                        self.requests_closed();
                        self.abandon_drain();
                        self.wind_down(&stop, cycle, requests).await;
                        return self.after_stop(Reason::by_you());
                    };
                    match self.route(call) {
                        Routed::Answered => {}
                        Routed::Stop(reply) => {
                            self.wind_down(&stop, cycle, requests).await;
                            let next = match &draining {
                                Some(drain) => self.end_for_update(&drain.version, Reason::BY_YOU),
                                None => self.after_stop(Reason::by_you()),
                            };
                            self.reply_state(reply);
                            return next;
                        }
                        Routed::Quit(reply) => {
                            self.abandon_drain();
                            self.wind_down(&stop, cycle, requests).await;
                            let next = self.after_stop(Reason::by_you());
                            self.reply_state(reply);
                            return next;
                        }
                        Routed::Begin(Method::DrainForUpdate { version, requester }, reply) => {
                            draining = Some(self.begin_drain(version, requester, reply));
                        }
                        Routed::Begin(_, reply) => self.reply_state(reply),
                        Routed::Configure(_, _, reply) if configuring.is_some() => {
                            let _ = reply.send(Err(ApiError::new(
                                ErrorCode::ConfigApplying,
                                "an edit of the configuration is being checked",
                            )));
                        }
                        Routed::Configure(request, check, reply) => {
                            configuring =
                                Some(Box::pin(self.configure_running(request, check, reply)));
                        }
                    }
                }
            }
        }
    }

    /// starts a drain for an update to `version` and answers `reply` with it.
    fn begin_drain(
        &self,
        version: String,
        requester: Option<oneshot::Receiver<()>>,
        reply: Reply,
    ) -> Draining {
        let bound = self.settings.drain_bound;
        self.log.info(&format!(
            "Draining for the update to {version}: nothing registers, idle runners are stopped, and busy runners finish their jobs, for at most {} s.",
            bound.as_secs()
        ));
        self.inner.borrow_mut().drain = Some(Drain {
            version: version.clone(),
            waiting: self.waited_for(),
            deadline: SystemTime::now() + bound,
        });
        self.drain.send_replace(true);
        self.publish();
        let _ = reply.send(Ok(self.drain_answer()));
        Draining {
            version,
            deadline: Instant::now() + bound,
            requester,
        }
    }

    /// ends the agent at once for an update to `version` asked for while the runners
    /// are stopped, and answers `reply`; the update keeps a stop by you or by a signal,
    /// and an error stop starts the runners again after it.
    fn end_stopped_for_update(&self, version: String, reply: Reply) -> Next {
        let runners = match &self.inner.borrow().phase {
            Phase::Stopped(reason) if reason.code == Reason::BY_YOU || reason.is_signal() => {
                reason.code
            }
            _ => RUNNERS_RUNNING,
        };
        self.log.info(&format!(
            "A drain for the update to {version} was asked for while the runners are stopped, so the agent ends for it now."
        ));
        self.exit.set(Some(UPDATE));
        *self.update.borrow_mut() = Some(UpdateEnding::with_runners(&version, runners));
        self.inner.borrow_mut().drain = Some(Drain {
            version,
            waiting: 0,
            deadline: SystemTime::now(),
        });
        self.set_phase(Phase::Quitting);
        let _ = reply.send(Ok(self.drain_answer()));
        Next::Exit
    }

    /// forgets a drain the agent gives up for an end of another kind, so the snapshot
    /// stops showing it before the stop begins.
    fn abandon_drain(&self) {
        self.inner.borrow_mut().drain = None;
    }

    /// the answer to `drain_for_update`: the state and the drain the snapshot shows.
    fn drain_answer(&self) -> serde_json::Value {
        json!({
            "state": self.phase_name(),
            "update": self.snapshot().agent.update,
        })
    }

    /// the runners a drain waits for: every slot still running a container, which
    /// includes an idle runner until its stop ends and one whose stop and kill failed.
    fn waited_for(&self) -> u32 {
        let waited = self
            .board
            .slot_rows()
            .into_iter()
            .filter(|row| {
                matches!(
                    row.state,
                    SlotState::Running(_) | SlotState::RunningVm { .. }
                )
            })
            .count();
        u32::try_from(waited).unwrap_or(u32::MAX)
    }

    /// refreshes the count a drain waits for, and says whether every slot is drained.
    fn drain_progress(&self) -> bool {
        let waiting = self.waited_for();
        if let Some(drain) = self.inner.borrow_mut().drain.as_mut() {
            drain.waiting = waiting;
        }
        self.board
            .slot_rows()
            .iter()
            .all(|row| row.state == SlotState::Drained)
    }

    /// ends the agent for an update to `version`, once its runners have stopped;
    /// `runners` is how they stood, which a stop all during the drain's last steps
    /// makes a stop by you.
    fn end_for_update(&self, version: &str, runners: &str) -> Next {
        self.inner.borrow_mut().drain = None;
        if self.exit.get().is_none() {
            let runners = if self.stopped_in_drain.get() {
                Reason::BY_YOU
            } else {
                runners
            };
            self.exit.set(Some(UPDATE));
            *self.update.borrow_mut() = Some(UpdateEnding::with_runners(version, runners));
        }
        self.after_stop(Reason::by_you())
    }

    /// what a core that ended without a stop means for the agent.
    fn cycle_ended(&self, end: CycleEnd) -> Next {
        self.apply_cut_short("failed", Some("the runtime core ended".to_string()));
        self.capture_skips();
        let reason = match end {
            CycleEnd::StopRequested | CycleEnd::Drained => Reason::by_you(),
            CycleEnd::LimitReached => {
                self.log.warn(
                    "The runtime core failed too often, so the agent is stopped. \
                     Start all runners again to resume.",
                );
                Reason::new(
                    Reason::RESTART_LIMIT,
                    "the runtime core failed too often within 10 minutes",
                )
            }
            CycleEnd::NothingToRun => Reason::new(Reason::NO_POOL_STARTED, "no pool could start"),
            CycleEnd::ImageRefused(refusal) => {
                self.log.warn(&format!("The agent is stopped: {refusal}."));
                Reason::new(Reason::IMAGE_UNUSABLE, refusal)
            }
        };
        self.after_stop(reason)
    }

    /// asks the core to stop and runs the container steps within the exit deadline,
    /// dropping whatever still runs; the containers are read first, because dropping
    /// a worker forgets its container.
    async fn wind_down<F: Future<Output = CycleEnd>>(
        &self,
        stop: &watch::Sender<bool>,
        cycle: Pin<Box<F>>,
        requests: &mut Requests,
    ) {
        let containers = self.backend.running_containers();
        let _ = stop.send(true);
        self.apply_cut_short("abandoned", None);
        self.set_phase(Phase::Stopping);
        let steps_done = Cell::new(false);
        let work = async {
            let steps = async {
                self.container_steps(containers).await;
                steps_done.set(true);
            };
            let both = async {
                tokio::join!(steps, cycle);
            };
            if timeout(self.settings.times.exit_deadline, both)
                .await
                .is_err()
            {
                self.log.warn(&format!(
                    "The stop did not finish within {} s, so what still runs is ended now.",
                    self.settings.times.exit_deadline.as_secs()
                ));
                if !steps_done.get() {
                    self.containers_removed.set(false);
                }
            }
        };
        self.serve(requests, false, work).await;
        self.capture_skips();
    }

    /// runs `work` while answering calls; with `abortable`, a stop or a quit ends the
    /// wait and returns `None`, and without it the work finishes first.
    async fn serve<T>(
        &self,
        requests: &mut Requests,
        abortable: bool,
        work: impl Future<Output = T>,
    ) -> Option<T> {
        let mut work = pin!(work);
        let mut ticker = ticker();
        let mut open = true;
        loop {
            tokio::select! {
                biased;
                output = &mut work => return Some(output),
                () = self.exit_asked() => {
                    self.abandon_drain();
                    if abortable {
                        return None;
                    }
                }
                _ = ticker.tick() => self.refresh(),
                call = requests.recv(), if open => match call {
                    None => open = false,
                    Some(call) => {
                        if self.answer_busy(call) && abortable {
                            return None;
                        }
                    }
                },
            }
        }
    }

    /// answers a call that arrives during a transition; true when it asks to stop or
    /// to end.
    fn answer_busy(&self, call: Call) -> bool {
        match self.route(call) {
            Routed::Answered => false,
            Routed::Stop(reply) => {
                // a stop during a drain's last steps ends the agent for the update, so
                // it answers as a stop earlier in the drain does
                let state = if self.inner.borrow().drain.is_some() {
                    self.stopped_in_drain.set(true);
                    "quitting"
                } else {
                    "stopped"
                };
                let _ = reply.send(Ok(json!({ "state": state })));
                true
            }
            Routed::Quit(reply) => {
                self.abandon_drain();
                let _ = reply.send(Ok(json!({ "state": "quitting" })));
                true
            }
            Routed::Begin(_, reply) => {
                self.reply_state(reply);
                false
            }
            Routed::Configure(_, _, reply) => {
                let _ = reply.send(self.busy());
                false
            }
        }
    }

    /// answers a call the way every phase does, so that a handler keeps only what it
    /// does itself with the methods that change the agent's state: a stateless method
    /// and a refusal are answered here, a quit has set the exit.
    fn route(&self, Call { method, reply }: Call) -> Routed {
        let method = match self.simple(method) {
            Ok(result) => {
                let _ = reply.send(result);
                return Routed::Answered;
            }
            Err(method) => method,
        };
        if matches!(
            method,
            Method::StopAll | Method::Quit | Method::Build | Method::StartAll | Method::Launch
        ) {
            if matches!(method, Method::StopAll)
                && matches!(self.inner.borrow().phase, Phase::Stopping)
            {
                self.stop_asked.set(true);
            }
            self.cancel_resume(&method);
        }
        if matches!(
            method,
            Method::ConfigEdit { .. } | Method::ConfigReload { .. }
        ) {
            let request = self
                .config_mode()
                .and_then(|mode| Ok((mode, self.config_request(method)?)));
            let result = match request {
                Ok((Mode::Apply, (request, check))) => {
                    return Routed::Configure(request, check, reply);
                }
                Ok((Mode::Write, (request, check))) => self.configure_stopped(request, check),
                Err(error) => Err(error),
            };
            let _ = reply.send(result);
            return Routed::Answered;
        }
        match self.action(&method) {
            Action::Begin => Routed::Begin(method, reply),
            Action::Stop => Routed::Stop(reply),
            Action::Quit => {
                self.exit.set(Some(QUIT));
                Routed::Quit(reply)
            }
            other => {
                let _ = reply.send(self.answer(other));
                Routed::Answered
            }
        }
    }

    /// the callers are gone, so the agent ends as if it had been asked to quit.
    fn requests_closed(&self) {
        self.exit.set(Some(QUIT));
    }

    fn reply_state(&self, reply: Reply) {
        let _ = reply.send(Ok(self.state_result()));
    }

    /// what the agent is doing now decides what a lifecycle method does.
    fn action(&self, method: &Method) -> Action {
        let inner = self.inner.borrow();
        inner.phase.action(method, inner.drain.is_some())
    }

    /// the answer to a method that changes nothing.
    fn answer(&self, action: Action) -> ApiResult {
        match action {
            Action::Busy => self.busy(),
            Action::Refuse(message) => refused(message),
            _ => Ok(self.state_result()),
        }
    }

    /// runs the core, and runs it again after each failure until the policy gives up
    /// or a stop is asked for.
    async fn core_cycle(&self, plan: &Plan, mut stop: watch::Receiver<bool>) -> CycleEnd {
        loop {
            // an edit written since the start is the configuration a restart runs
            let plan = self
                .inner
                .borrow()
                .plan()
                .cloned()
                .unwrap_or_else(|| plan.clone());
            let (orders, received) = mpsc::unbounded_channel();
            *self.orders.borrow_mut() = Some(orders);
            let result = CatchPanic(Box::pin(self.core().run(&plan, stop.clone(), received))).await;
            *self.orders.borrow_mut() = None;
            let failed_at = self.clock.now();
            if *stop.borrow() {
                return CycleEnd::StopRequested;
            }
            let draining = *self.drain.borrow();
            if draining && matches!(result, Ok(Ok(()))) {
                return CycleEnd::Drained;
            }
            let failure = match result {
                Ok(Err(failure)) => failure,
                Ok(Ok(())) => CoreFailure {
                    message: "the runtime core ended without being asked to".to_string(),
                    containers: Vec::new(),
                    ending: Ending::Ordinary,
                },
                // the panic unwound through the workers, so their containers are
                // still recorded by the backend and nowhere else
                Err(message) => CoreFailure {
                    message,
                    containers: self.backend.running_containers(),
                    ending: Ending::Ordinary,
                },
            };
            let message = scrub_error_text(&failure.message, "");
            match failure.ending {
                Ending::ImageRefused => {
                    self.container_steps(failure.containers).await;
                    return CycleEnd::ImageRefused(message);
                }
                Ending::NothingToRun => {
                    self.log.warn(&message);
                    self.container_steps(failure.containers).await;
                    return CycleEnd::NothingToRun;
                }
                Ending::Ordinary | Ending::PrerequisiteRefused => {}
            }
            self.log
                .warn(&format!("The runtime core failed: {message}"));
            self.apply_cut_short(
                "failed",
                Some(format!("the runtime core failed: {message}")),
            );
            if draining {
                // a drain starts nothing again, and its last steps begin here
                self.drain_ending.set(true);
                self.container_steps(failure.containers).await;
                return CycleEnd::Drained;
            }
            let verdict = self.policy.borrow_mut().record_failure(failed_at);
            self.container_steps(failure.containers).await;
            match verdict {
                Verdict::Stop => return CycleEnd::LimitReached,
                Verdict::RestartAfter(delay) => {
                    self.log.warn(&format!(
                        "Restarting the runtime core in {} s.",
                        delay.as_secs()
                    ));
                    self.inner.borrow_mut().restart_due = Some(failed_at + delay);
                    self.publish();
                    let mut drain = self.drain.subscribe();
                    let drained = tokio::select! {
                        stopped = sleep_or_stop(self.clock, &mut stop, delay) => {
                            if stopped {
                                self.inner.borrow_mut().restart_due = None;
                                return CycleEnd::StopRequested;
                            }
                            false
                        }
                        _ = drain.wait_for(|draining| *draining) => true,
                    };
                    self.inner.borrow_mut().restart_due = None;
                    if drained {
                        return CycleEnd::Drained;
                    }
                }
            }
        }
    }

    /// builds the image the configuration names while the runners are stopped; the
    /// call is answered once the build has started, and the snapshot tells the rest.
    async fn building(&self, requests: &mut Requests, reply: Reply) -> Next {
        let (image, pools) = match self.image_to_build() {
            Ok(build) => build,
            Err(message) => {
                let _ = reply.send(refused(message));
                return Next::Idle;
            }
        };
        let started = SystemTime::now();
        self.inner.borrow_mut().build = Some(BuildInfo {
            started: millis(started),
            outcome: BUILDING.to_string(),
            finished: None,
            message: None,
            golden_vms: self
                .builder
                .golden_vms(&image, &pools)
                .iter()
                .map(golden_vm_build)
                .collect(),
        });
        self.log.info(&format!("Building {image}."));
        self.set_phase(Phase::Building);
        let _ = reply.send(Ok(
            json!({ "state": "building", "started": millis(started) }),
        ));

        let (stop, stop_receiver) = watch::channel(None::<Instant>);
        let progress = |covered: &[GoldenVmProgress]| self.golden_vms_progress(covered);
        let mut work = pin!(
            self.builder
                .build(&image, &pools, self.log, stop_receiver, &progress)
        );
        let mut waiting: Vec<Reply> = Vec::new();
        let mut cancelled = false;
        let mut ticker = ticker();
        let mut open = true;
        let outcome = loop {
            let deadline = stop
                .borrow()
                .map(|at| at + self.settings.times.exit_deadline);
            tokio::select! {
                biased;
                outcome = &mut work => break outcome,
                () = sleep_until(deadline.unwrap_or_else(Instant::now)), if deadline.is_some() => {
                    break Err(format!(
                        "the build did not end within {} s of the stop, so what still runs is \
                         ended now; the image {image} may hold the previous image or the new one",
                        self.settings.times.exit_deadline.as_secs()
                    ));
                }
                () = self.exit_asked() => cancelled |= self.cancel_build(&stop),
                _ = ticker.tick() => self.refresh(),
                call = requests.recv(), if open => match call {
                    None => open = false,
                    Some(call) => match self.route(call) {
                        Routed::Answered => {}
                        Routed::Stop(reply) | Routed::Quit(reply) => {
                            cancelled |= self.cancel_build(&stop);
                            waiting.push(reply);
                        }
                        Routed::Begin(_, reply) => self.reply_state(reply),
                        Routed::Configure(_, _, reply) => {
                            let _ = reply.send(self.busy());
                        }
                    },
                },
            }
        };
        let reason = self.build_ended(requests, &image, outcome, cancelled).await;
        let next = self.after_stop(reason);
        for reply in waiting {
            let _ = reply.send(Ok(self.state_result()));
        }
        next
    }

    /// records how each golden VM of the build stands, for the snapshot.
    fn golden_vms_progress(&self, covered: &[GoldenVmProgress]) {
        if let Some(build) = self.inner.borrow_mut().build.as_mut() {
            build.golden_vms = covered.iter().map(golden_vm_build).collect();
        }
        self.publish();
    }

    /// asks the build to stop; true when this asked.
    fn cancel_build(&self, stop: &watch::Sender<Option<Instant>>) -> bool {
        if stop.borrow().is_some() {
            return false;
        }
        self.log.info("Stopping: the build is aborted.");
        stop.send_replace(Some(Instant::now()));
        true
    }

    /// the image the configuration names, and its pools, which tell an axmc build which
    /// golden VMs to make.
    fn image_to_build(&self) -> Result<(String, Vec<ConfiguredPool>), String> {
        let plan = self.inner.borrow().plan().cloned().ok_or_else(|| {
            "the image name comes from the configuration, and the agent holds none that \
             is valid"
                .to_string()
        })?;
        match image_name(&plan) {
            image if image.contains('@') => Err(format!(
                "the image name {image} names a digest, which cannot be tagged; give it a tag instead"
            )),
            image => Ok((image.to_string(), ConfiguredPool::of_plan(&plan))),
        }
    }

    /// records how the build ended and the image it left, and says why the agent is
    /// stopped; the image is checked while calls are still answered, and a stop or a
    /// quit during the build skips the check or during the check abandons it.
    async fn build_ended(
        &self,
        requests: &mut Requests,
        image: &str,
        outcome: Result<(), String>,
        cancelled: bool,
    ) -> Reason {
        let finished = Some(millis(SystemTime::now()));
        let (word, message, reason) = match outcome {
            Ok(()) => (READY, None, Reason::by_you()),
            Err(error) => {
                let error = scrub_error_text(&error, "");
                if cancelled {
                    (CANCELLED, Some(error), Reason::by_you())
                } else {
                    self.log.warn(&format!("The image build failed: {error}"));
                    let reason = Reason::new(
                        Reason::IMAGE_BUILD_FAILED,
                        format!("the image build failed: {error}"),
                    );
                    (FAILED, Some(error), reason)
                }
            }
        };
        if word == READY && !cancelled {
            // the build may have replaced the golden macOS VM too, so its record follows
            // the check, as `start`'s check records it
            let check = async {
                check_image(self.backend, &self.board, image).await;
                if let Some(golden) = self.backend.golden_macos() {
                    self.board.record_macos_golden(golden);
                }
            };
            self.serve(requests, true, check).await;
        }
        if let Some(build) = self.inner.borrow_mut().build.as_mut() {
            build.outcome = word.to_string();
            build.finished = finished;
            settle_golden_vms(&mut build.golden_vms, word, message.as_deref());
            build.message = message;
        }
        reason
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn golden_vms_of(outcomes: &[&str]) -> Vec<GoldenVmBuild> {
        outcomes
            .iter()
            .map(|outcome| GoldenVmBuild {
                name: "vm".to_string(),
                outcome: (*outcome).to_string(),
                message: None,
            })
            .collect()
    }

    fn settled(outcomes: &[&str], word: &str) -> Vec<(String, Option<String>)> {
        let mut golden_vms = golden_vms_of(outcomes);
        settle_golden_vms(&mut golden_vms, word, Some("the build broke"));
        golden_vms
            .into_iter()
            .map(|golden| (golden.outcome, golden.message))
            .collect()
    }

    #[test]
    fn a_build_that_ends_settles_only_the_golden_vms_it_left_building() {
        let none = || None;
        let broke = || Some("the build broke".to_string());
        assert_eq!(
            settled(&[READY, BUILDING], CANCELLED),
            [(READY.to_string(), none()), (CANCELLED.to_string(), none())]
        );
        assert_eq!(
            settled(&[BUILDING, BUILDING], CANCELLED),
            [
                (CANCELLED.to_string(), none()),
                (NOT_STARTED.to_string(), none())
            ]
        );
        assert_eq!(
            settled(&[READY, BUILDING], FAILED),
            [(READY.to_string(), none()), (FAILED.to_string(), broke())]
        );
        assert_eq!(
            settled(&[READY, BUILDING], READY),
            [(READY.to_string(), none()), (BUILDING.to_string(), none())]
        );
    }

    #[test]
    fn each_golden_vm_outcome_has_its_wire_word_and_only_a_failure_has_a_message() {
        let words = [
            (GoldenVmOutcome::Building, BUILDING, None),
            (GoldenVmOutcome::Built, READY, None),
            (
                GoldenVmOutcome::Failed("no  disk".to_string()),
                "failed",
                Some("no disk".to_string()),
            ),
            (GoldenVmOutcome::Cancelled, "cancelled", None),
            (GoldenVmOutcome::NotStarted, "not_started", None),
        ];
        for (outcome, word, message) in words {
            let wire = golden_vm_build(&GoldenVmProgress {
                name: "vm".to_string(),
                outcome,
            });
            assert_eq!((wire.outcome.as_str(), wire.message), (word, message));
        }
    }
}
