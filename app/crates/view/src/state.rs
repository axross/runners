//! where Marshal is, as one value the rest of the view reads: the agent's state from
//! the snapshot, the app's own connection, and an action not yet in the snapshot.

use marshal_cli::agent::StopReason;
use marshal_cli::agent::machine::RESUME_WAITING;
use marshal_cli::agent::snapshot::{
    ImageInfo, PoolInfo, Reason, RunnerState, Snapshot, WarningKind,
};
use marshal_cli::agent::tokens::NO_TOKEN;
use marshal_cli::runtime::registration::REJECTED_MARK;

use crate::input::{Cause, Connection, Input, PendingKind};
use crate::text::plain;
use crate::tokens::skip_cause;

/// why the agent is stopped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Stop {
    ByYou,
    NoConfiguration,
    InvalidConfiguration,
    ImageUnusable,
    NoPoolStarted,
    RestartLimit,
    ImageBuildFailed,
    /// a sleep, a network change or too many resumes stopped every runner.
    Signal(String),
    /// a code this reader does not know, or none.
    Other(String),
}

impl Stop {
    fn of(reason: Option<&Reason>) -> Self {
        let Some(reason) = reason else {
            return Self::Other(String::new());
        };
        match reason.code.as_str() {
            StopReason::BY_YOU => Self::ByYou,
            StopReason::NO_CONFIGURATION => Self::NoConfiguration,
            StopReason::INVALID_CONFIGURATION => Self::InvalidConfiguration,
            StopReason::IMAGE_UNUSABLE => Self::ImageUnusable,
            StopReason::NO_POOL_STARTED => Self::NoPoolStarted,
            StopReason::RESTART_LIMIT => Self::RestartLimit,
            StopReason::IMAGE_BUILD_FAILED => Self::ImageBuildFailed,
            code if StopReason::is_signal_code(code) => Self::Signal(code.to_string()),
            other => Self::Other(other.to_string()),
        }
    }

    /// whether the stop means something went wrong; an unknown code is not taken for
    /// an error. a sleep or a network change is not one while a resume is armed
    /// (`resume_armed`), because the runners start again on their own.
    pub fn is_error(&self, resume_armed: bool) -> bool {
        match self {
            Self::ByYou | Self::Other(_) => false,
            Self::Signal(_) if !self.resumed_too_often() => !resume_armed,
            _ => true,
        }
    }

    /// whether the runners resumed too often, so no resume is ever armed.
    pub fn resumed_too_often(&self) -> bool {
        matches!(self, Self::Signal(code) if code == StopReason::RESUMED_TOO_OFTEN)
    }

    /// whether the configuration cannot be used, so no image name is known.
    pub fn lacks_configuration(&self) -> bool {
        matches!(self, Self::NoConfiguration | Self::InvalidConfiguration)
    }
}

/// the states of the plan's availability table, with the app's own beside the agent's.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Resident {
    StartingMarshal,
    NoAgent,
    NotAnswering,
    LockHeld,
    OutsideApplications,
    Quitting,
    LostContact {
        last_heard_ms: u64,
        cause: Cause,
    },
    Running,
    Resuming,
    Stopping,
    Building {
        stopping: bool,
    },
    Stopped(Stop),
    /// an agent state this reader does not know.
    Unknown(String),
}

/// what the image check last found, and whether the image should be built again.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageStatus {
    Missing,
    Mismatched,
    OutOfDate,
    Current,
    Unchecked,
}

const CONTRACT_LINE: &str = "image-contract";

impl ImageStatus {
    fn of(image: Option<&ImageInfo>) -> Self {
        let Some(image) = image else {
            return Self::Unchecked;
        };
        let contract = image
            .lines
            .iter()
            .find(|line| line.name == CONTRACT_LINE)
            .map_or("", |line| line.value.as_str());
        match contract {
            "missing" => Self::Missing,
            "not checked" | "" => Self::Unchecked,
            word if word.starts_with("mismatch") => Self::Mismatched,
            _ if image.known_warnings().any(|(kind, _)| {
                matches!(kind, WarningKind::ImageOld | WarningKind::PackagesOld)
            }) =>
            {
                Self::OutOfDate
            }
            _ => Self::Current,
        }
    }

    /// whether the image cannot run jobs.
    pub fn is_unusable(self) -> bool {
        matches!(self, Self::Missing | Self::Mismatched)
    }
}

/// whether a runner's reason for backing off is GitHub not accepting the token.
pub fn is_rejection(reason: &str) -> bool {
    reason.contains(REJECTED_MARK)
}

/// the sum of `counts`, held at `u32::MAX` rather than overflowing on a snapshot whose
/// numbers are absurd.
fn saturating_sum(counts: impl Iterator<Item = u32>) -> u32 {
    counts.fold(0, u32::saturating_add)
}

/// the listener of an on-demand pool.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listener<'a> {
    /// the pool's name as the snapshot has it, which keys the settle.
    pub pool: &'a str,
    /// the pool's name as display text.
    pub name: String,
    /// whether the listener listens: any other state, and a skipped pool, do not.
    pub listening: bool,
}

pub struct Context<'a> {
    pub input: &'a Input<'a>,
    pub snapshot: Option<&'a Snapshot>,
    pub resident: Resident,
    /// when the state began, in milliseconds since the Unix epoch.
    pub since_ms: u64,
    /// every runner up, the on-demand ones included: the agent's total. It answers
    /// whether a job may be running; the count the summary shows is
    /// [`Self::always_on_up`] against [`Self::always_on_wanted`].
    pub up_in_all_pools: u32,
    /// the runners up in the always-on pools.
    pub always_on_up: u32,
    /// the slots of the always-on pools, the target the count is against.
    pub always_on_wanted: u32,
    /// the always-on count the icon, tooltip, menu and announcement show.
    pub always_on_up_settled: u32,
    /// the runners up in the on-demand pools, which the count leaves out.
    pub on_demand_up: u32,
    /// every on-demand pool's listener, in the snapshot's order.
    pub listeners: Vec<Listener<'a>>,
    /// the pools whose listener does not listen now.
    pub not_listening: Vec<String>,
    /// the pools the icon, tooltip, menu and announcement show as not listening.
    pub not_listening_settled: Vec<String>,
    pub configuration_path: String,
    pub image: ImageStatus,
    pub image_name: Option<String>,
    pub restart_due: Option<u64>,
    pub pools: &'a [PoolInfo],
}

impl<'a> Context<'a> {
    pub fn new(input: &'a Input<'a>) -> Self {
        let snapshot = input.snapshot;
        let mut resident = resident_of(input);
        let mut since_ms = snapshot.map_or(0, |snapshot| snapshot.agent.since);
        if let Some(pending) = input.pending {
            let next = match (pending.kind, &resident) {
                (PendingKind::StopAll, Resident::Running | Resident::Resuming) => {
                    Some(Resident::Stopping)
                }
                (PendingKind::StartAll, Resident::Stopped(_)) => Some(Resident::Resuming),
                (PendingKind::Build, Resident::Stopped(_)) => {
                    Some(Resident::Building { stopping: false })
                }
                (PendingKind::StopBuild, Resident::Building { .. }) => {
                    Some(Resident::Building { stopping: true })
                }
                _ => None,
            };
            if let Some(next) = next {
                resident = next;
                if pending.kind != PendingKind::StopBuild {
                    since_ms = pending.since_ms;
                }
            }
        }
        let pools = snapshot.map_or(&[][..], |snapshot| snapshot.pools.as_slice());
        let always_on = || pools.iter().filter(|pool| pool.on_demand.is_none());
        // an edit that lowers a pool's slots leaves the runners above them running until
        // they stop, and they are not counted, so a surplus cannot hide a missing runner
        let always_on_up = saturating_sum(always_on().map(|pool| pool.runners_up.min(pool.slots)));
        let always_on_wanted = saturating_sum(always_on().map(|pool| pool.slots));
        let listeners: Vec<Listener<'a>> = pools
            .iter()
            .filter_map(|pool| {
                let info = pool.on_demand.as_ref()?;
                Some(Listener {
                    pool: &pool.name,
                    name: plain(&pool.name),
                    listening: info.state == "listening" && pool.state != "skipped",
                })
            })
            .collect();
        let names = |keep: &dyn Fn(&Listener<'_>) -> bool| -> Vec<String> {
            listeners
                .iter()
                .filter(|listener| keep(listener))
                .map(|listener| listener.name.clone())
                .collect()
        };
        let not_listening = names(&|listener| !listener.listening);
        let not_listening_settled = match input.settled_not_listening {
            Some(shown) => names(&|listener| shown.contains(listener.pool)),
            None => not_listening.clone(),
        };
        let image_info = snapshot.and_then(|snapshot| snapshot.images.first());
        Self {
            input,
            snapshot,
            resident,
            since_ms,
            up_in_all_pools: snapshot.map_or(0, |snapshot| snapshot.runners_up),
            always_on_up,
            always_on_wanted,
            // the settle holds the highest count of the last 30 s, and an edit can
            // lower the slots at once, so the count is held to the slots as they are
            always_on_up_settled: input
                .settled_up
                .unwrap_or(always_on_up)
                .min(always_on_wanted),
            on_demand_up: saturating_sum(
                pools
                    .iter()
                    .filter(|pool| pool.on_demand.is_some())
                    .map(|pool| pool.runners_up),
            ),
            listeners,
            not_listening,
            not_listening_settled,
            configuration_path: snapshot
                .map(|snapshot| plain(&snapshot.configuration.path))
                .filter(|path| !path.is_empty())
                .unwrap_or_else(|| input.words.default_configuration.to_string()),
            image: ImageStatus::of(image_info),
            image_name: image_info
                .map(|image| plain(&image.name))
                .filter(|name| !name.is_empty()),
            restart_due: snapshot.and_then(|snapshot| snapshot.agent.restart_due),
            pools,
        }
    }

    /// the snapshot's resume after a signal stop: `waiting`, `no_gateway`, or none.
    pub fn resume(&self) -> Option<&str> {
        self.snapshot?.lifecycle.as_ref()?.resume.as_deref()
    }

    /// whether a resume waits for the network the runners stopped on.
    pub fn resume_armed(&self) -> bool {
        self.resume() == Some(RESUME_WAITING)
    }

    /// whether the host has only on-demand pools: at least one pool is listed and every
    /// listed pool is on-demand. It has no slots to count, so its summary counts the
    /// listeners that listen.
    pub fn only_on_demand(&self) -> bool {
        !self.pools.is_empty() && self.listeners.len() == self.pools.len()
    }

    /// how many on-demand pools there are.
    pub fn on_demand_pools(&self) -> u32 {
        u32::try_from(self.listeners.len()).unwrap_or(u32::MAX)
    }

    /// the listeners that listen now.
    pub fn listening(&self) -> u32 {
        self.on_demand_pools()
            .saturating_sub(u32::try_from(self.not_listening.len()).unwrap_or(u32::MAX))
    }

    /// the listeners the icon, tooltip, menu and announcement show as listening.
    pub fn listening_settled(&self) -> u32 {
        self.on_demand_pools()
            .saturating_sub(u32::try_from(self.not_listening_settled.len()).unwrap_or(u32::MAX))
    }

    /// whether the agent runs the pools, the time the count is settled.
    pub fn agent_runs(&self) -> bool {
        matches!(self.resident, Resident::Running | Resident::Resuming)
    }

    /// whether the window shows a list of pools, as against the whole window saying why
    /// Marshal does not control the runners.
    pub fn has_list(&self) -> bool {
        self.snapshot.is_some()
            && !matches!(
                self.resident,
                Resident::StartingMarshal
                    | Resident::NoAgent
                    | Resident::NotAnswering
                    | Resident::LockHeld
                    | Resident::OutsideApplications
            )
    }

    /// whether the list shown is the last one heard, not a live one.
    pub fn is_stale(&self) -> bool {
        matches!(self.resident, Resident::LostContact { .. })
    }

    /// whether every pool waits for Docker.
    pub fn waiting_for_docker(&self) -> bool {
        !self.pools.is_empty()
            && self
                .pools
                .iter()
                .all(|pool| pool.state == "waiting_for_docker")
    }

    /// whether the runners are listed and every one backs off.
    pub fn every_runner_backs_off(&self) -> bool {
        let mut runners = self.pools.iter().flat_map(|pool| &pool.runners).peekable();
        runners.peek().is_some() && runners.all(|runner| runner.kind() == RunnerState::BackingOff)
    }

    /// whether every pool is skipped for want of a token.
    pub fn every_pool_lacks_a_token(&self) -> bool {
        !self.pools.is_empty()
            && self.pools.iter().all(|pool| {
                pool.state != "running" && pool.reason.as_deref().map(skip_cause) == Some(NO_TOKEN)
            })
    }
}

fn resident_of(input: &Input<'_>) -> Resident {
    match input.connection {
        Connection::StartingMarshal => Resident::StartingMarshal,
        Connection::NoAgent => Resident::NoAgent,
        Connection::NotAnswering => Resident::NotAnswering,
        Connection::LockHeld => Resident::LockHeld,
        Connection::OutsideApplications => Resident::OutsideApplications,
        Connection::Quitting => Resident::Quitting,
        Connection::LostContact {
            last_heard_ms,
            cause,
        } => Resident::LostContact {
            last_heard_ms,
            cause,
        },
        Connection::Connected => input
            .snapshot
            .map_or(Resident::StartingMarshal, agent_state),
    }
}

fn agent_state(snapshot: &Snapshot) -> Resident {
    match snapshot.agent.state.as_str() {
        "running" => Resident::Running,
        "resuming" => Resident::Resuming,
        "stopping" => Resident::Stopping,
        "building" => Resident::Building { stopping: false },
        "quitting" => Resident::Quitting,
        "stopped" => Resident::Stopped(Stop::of(snapshot.agent.reason.as_ref())),
        other => Resident::Unknown(plain(other)),
    }
}
