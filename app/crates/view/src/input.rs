//! what the view is computed from: the latest snapshot from the agent and the app's
//! own state, which no snapshot carries.

use std::collections::{BTreeMap, BTreeSet};

use marshal_cli::agent::snapshot::Snapshot;
use marshal_cli::github_status::GithubStatus;

use crate::clock::Clock;
use crate::host::{HostWords, WINDOWS};
use crate::update_row::UpdateState;

/// why the app lost contact with a running agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cause {
    /// the connection dropped, and Marshal is starting the agent again, once.
    Dropped,
    /// Marshal started the agent again and it did not answer.
    RestartFailed,
    /// the agent answered `busy`; Marshal tries again every 5 s.
    Busy,
}

/// the app's connection to its agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Connection {
    /// Marshal is starting, or connecting to its agent.
    StartingMarshal,
    /// the snapshot is the agent's latest.
    Connected,
    /// the connection ended; the last snapshot stays, with when it was last heard.
    LostContact { last_heard_ms: u64, cause: Cause },
    /// no agent started, or none came back after the one restart.
    NoAgent,
    /// the channel exists, and the agent did not complete the handshake in 5 s.
    NotAnswering,
    /// the lock is held and the user's channel does not answer protocol version 2.
    LockHeld,
    /// this copy runs outside Applications, so it starts and controls no agent.
    OutsideApplications,
    /// the app is ending.
    Quitting,
}

/// an action the app sent and the snapshot does not show yet, so the view shows its
/// transition at once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PendingKind {
    StopAll,
    StartAll,
    Build,
    StopBuild,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pending {
    pub kind: PendingKind,
    /// when the user chose it, in milliseconds since the Unix epoch.
    pub since_ms: u64,
}

/// why a token was not saved; none of these holds a token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotSaved {
    /// the token was over 1,280 UTF-16 code units.
    TooLong,
    /// the store refused it; `detail` is the platform's own words, when it gave any.
    Store { detail: Option<String> },
    /// the agent refused it, in its own words.
    Refused(String),
    /// contact with the agent was lost.
    LostContact,
}

/// what the latest save or removal of a repository's token came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TokenResult {
    /// saved; `started` names the pools the save started, see
    /// [`crate::tokens::pools_started_by`].
    Saved {
        started: Vec<String>,
    },
    Removed,
    NotSaved(NotSaved),
    /// a removal that failed, with why; the token is still stored.
    NotRemoved(String),
    /// a save or a removal the agent did not answer within the call's limit; it may
    /// still do it, so the snapshot says where the token stands.
    NotAnswered {
        removal: bool,
    },
}

/// the token forms as the page has them open. The view never holds a token or what is
/// typed: the page keeps that in its field and clears it when it submits.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TokenUi {
    /// the repository whose field is open.
    pub editing: Option<String>,
    /// the repository whose removal asks for confirmation.
    pub removing: Option<String>,
    /// the latest result for each repository.
    pub results: BTreeMap<String, TokenResult>,
}

/// what the latest change of one `[lifecycle]` setting came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingResult {
    /// written and in effect; `on` is the value written.
    Saved { on: bool },
    /// refused by the agent: `code` is its error code, `words` its message.
    Refused { code: String, words: String },
    /// contact with the agent was lost before it answered.
    LostContact,
    /// the agent did not answer within the call's limit; it may still write it.
    NotAnswered,
}

/// the settings as the app has them: the setting being written with the value it is
/// written as, and the latest result for each setting by its key.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SettingsUi {
    pub writing: Option<(String, bool)>,
    pub results: BTreeMap<String, SettingResult>,
}

/// the app's login item on macOS, as the app last learned it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoginItemState {
    On,
    WaitingForApproval,
    /// not registered, though Marshal registered it: someone removed it in Login Items.
    Removed,
    /// macOS refused to register it, with `SMAppService`'s error code.
    NotAdded {
        code: u32,
    },
    /// still registered or waiting for approval, as `SMAppService` refused to unregister
    /// it, with its error code, while the setting is off.
    NotRemoved {
        code: u32,
    },
    Off,
}

/// what the window knows of GitHub's view of the runners.
#[derive(Debug, Clone, Copy, Default)]
pub enum GithubFeed<'a> {
    /// the window is not shown, or the app holds no `github` subscription: the view
    /// shows no GitHub status.
    #[default]
    Off,
    /// the agent does not list the `github` topic.
    Unavailable,
    /// the agent has no room for another subscription; the app asks again every 60 s.
    UnavailableForNow,
    /// the app has held the subscription since `opened_ms`, and `status` is the agent's
    /// latest value, `None` until the first arrives.
    Live {
        opened_ms: u64,
        status: Option<&'a GithubStatus>,
    },
}

/// everything one view is computed from.
#[derive(Debug, Clone, Copy)]
pub struct Input<'a> {
    pub connection: Connection,
    /// the agent's latest snapshot, kept while contact is lost.
    pub snapshot: Option<&'a Snapshot>,
    pub pending: Option<Pending>,
    pub clock: Clock,
    /// the settled count of the always-on pools' runners up, from [`crate::Settled`];
    /// without it the pools' count as it is now is shown.
    pub settled_up: Option<u32>,
    /// the on-demand pools, by name, whose listener the icon, tooltip, menu and
    /// announcement show as not listening, from the [`crate::Tracker`]; without it the
    /// listeners as they are now are shown.
    pub settled_not_listening: Option<&'a BTreeSet<String>>,
    pub tokens: Option<&'a TokenUi>,
    pub settings: Option<&'a SettingsUi>,
    pub github: GithubFeed<'a>,
    /// the pools whose Open run found the job ended, with when, in milliseconds since
    /// the Unix epoch.
    pub ended_jobs: Option<&'a BTreeMap<String, u64>>,
    /// the words that name the operating system; W1's Windows words unless
    /// [`Input::words`] gives the host's.
    pub words: HostWords,
    /// whether the agent before this launch ended because Marshal's executable was
    /// moved, renamed or replaced while it ran.
    pub after_moved: bool,
    /// on macOS, the login item's state, `None` until the app has learned it.
    pub login_item: Option<LoginItemState>,
    /// the agent lists all three configuration methods.
    pub editor: bool,
    /// the app's own version, which the Settings tab names; empty until the app gives it.
    pub app_version: &'a str,
    /// the running bundle's notices path on the Mac, in place of the host's.
    pub notices_path: Option<&'a str>,
    /// what the app knows of its own update; without it the Settings tab says "Not
    /// checked yet."
    pub updates: Option<&'a UpdateState>,
}

impl<'a> Input<'a> {
    #[must_use]
    pub fn new(connection: Connection, snapshot: Option<&'a Snapshot>, clock: Clock) -> Self {
        Self {
            connection,
            snapshot,
            pending: None,
            clock,
            settled_up: None,
            settled_not_listening: None,
            tokens: None,
            settings: None,
            github: GithubFeed::Off,
            ended_jobs: None,
            words: WINDOWS,
            after_moved: false,
            login_item: None,
            editor: false,
            app_version: "",
            notices_path: None,
            updates: None,
        }
    }

    /// the app's own version, which the Settings tab shows.
    #[must_use]
    pub fn app_version(mut self, version: &'a str) -> Self {
        self.app_version = version;
        self
    }

    /// where the licence notices are, in place of [`HostWords::notices`].
    #[must_use]
    pub fn notices_path(mut self, path: Option<&'a str>) -> Self {
        self.notices_path = path;
        self
    }

    /// the app's own update state, which the Settings tab shows.
    #[must_use]
    pub fn updates(mut self, updates: &'a UpdateState) -> Self {
        self.updates = Some(updates);
        self
    }

    /// the login item's state as last learned, which only the Mac window shows.
    #[must_use]
    pub fn login_item(mut self, login_item: Option<LoginItemState>) -> Self {
        self.login_item = login_item;
        self
    }

    /// names the operating system with `words`, such as [`crate::HOST`]; they also say
    /// which system's settings the window draws.
    #[must_use]
    pub fn words(mut self, words: HostWords) -> Self {
        self.words = words;
        self
    }

    #[must_use]
    pub fn pending(mut self, pending: Option<Pending>) -> Self {
        self.pending = pending;
        self
    }

    #[must_use]
    pub fn settled(mut self, up: u32) -> Self {
        self.settled_up = Some(up);
        self
    }

    #[must_use]
    pub fn settled_not_listening(mut self, pools: &'a BTreeSet<String>) -> Self {
        self.settled_not_listening = Some(pools);
        self
    }

    #[must_use]
    pub fn tokens(mut self, tokens: &'a TokenUi) -> Self {
        self.tokens = Some(tokens);
        self
    }

    #[must_use]
    pub fn settings(mut self, settings: &'a SettingsUi) -> Self {
        self.settings = Some(settings);
        self
    }

    #[must_use]
    pub fn github(mut self, github: GithubFeed<'a>) -> Self {
        self.github = github;
        self
    }

    #[must_use]
    pub fn ended_jobs(mut self, ended: &'a BTreeMap<String, u64>) -> Self {
        self.ended_jobs = Some(ended);
        self
    }

    /// says this launch follows an agent that ended because Marshal was moved, renamed
    /// or replaced while it ran.
    #[must_use]
    pub fn after_moved(mut self, after_moved: bool) -> Self {
        self.after_moved = after_moved;
        self
    }

    /// the agent's welcome, not its version, determines whether an editor is offered.
    #[must_use]
    pub fn editor(mut self, supported: bool) -> Self {
        self.editor = supported;
        self
    }
}
