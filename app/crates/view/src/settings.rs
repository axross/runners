//! the Settings tab: the five `[lifecycle]` settings in two groups, each a checkbox with
//! its description, its state against its default, which macOS shares with Windows, and
//! a note when something about it needs saying. the agent writes a change; the view
//! shows what it came to.

use marshal_cli::agent::StopReason;
use marshal_cli::agent::config::problem;
use marshal_cli::agent::machine::{RESUME_NO_GATEWAY, RESUME_WAITING};
use marshal_cli::agent::snapshot::LifecycleInfo;
use marshal_cli::lifecycle_settings::Setting;
use serde::Serialize;

use crate::host::Platform;
use crate::input::{LoginItemState, SettingResult};
use crate::next_step::NextStep;
use crate::state::{Context, Resident, Stop};
use crate::text::{capitalised, plain};
use crate::update_row;
use crate::view::MessageLink;

fn intro(step: NextStep) -> String {
    format!(
        "Saved in config.toml as soon as you change it. An edit made in the file takes effect {}.",
        step.takes_effect()
    )
}

fn invalid(step: NextStep) -> String {
    format!(
        "Settings cannot be changed while config.toml has problems. Fix the file, then {}.",
        step.choose()
    )
}

const MISSING: &str = "Settings cannot be changed until config.toml exists.";

/// the chip the Settings tab carries while something there needs the user.
pub const NEEDS_ATTENTION: &str = "Needs attention";

/// why the network row cannot be changed on macOS.
const NETWORK_FIXED_ON_MACOS: &str =
    "macOS always stops the runners when the primary network changes.";

const LOGIN_ITEMS_PATH: &str =
    "System\u{a0}Settings >\u{a0}General >\u{a0}Login\u{a0}Items\u{a0}&\u{a0}Extensions";

/// the button under the first setting while the login item differs from it, in either
/// direction.
pub const OPEN_LOGIN_ITEMS: &str = "Open Login Items Settings";

/// a setting's label and description.
type Words = (&'static str, &'static str);

/// a setting's label and description on macOS, where `None` is the Windows word.
type MacWords = (Option<&'static str>, Option<&'static str>);

/// each setting with its group, and its words on Windows and on macOS, in the order the
/// window shows them. a macOS word that is `None` reads as the Windows one.
const SETTINGS: [(&str, Setting, Words, MacWords); 5] = [
    (
        "Starting Marshal",
        Setting::StartAtLogin,
        (
            "Start Marshal when I sign in",
            "Marshal starts with only its icon in the notification area.",
        ),
        (
            Some("Open Marshal when I log in"),
            Some("Marshal opens with only its icon in the menu bar."),
        ),
    ),
    (
        "Starting Marshal",
        Setting::StartRunnersOnLaunch,
        (
            "Start the runners when Marshal starts",
            "Applies when you launch Marshal or sign in, not after an update.",
        ),
        (
            Some("Start the runners when Marshal opens"),
            Some("Applies when you open Marshal or log in, not after an update."),
        ),
    ),
    (
        "Sleep and network",
        Setting::KeepAwake,
        (
            "Keep the computer awake while runners run",
            "Prevents idle sleep only. Closing the lid or choosing Sleep still sleeps.",
        ),
        (Some("Keep the Mac awake while runners run"), None),
    ),
    (
        "Sleep and network",
        Setting::StopOnNetworkChange,
        (
            "Stop the runners when the network changes",
            "A sleep or wake always stops them.",
        ),
        (
            None,
            Some("A sleep, wake or network change always stops them on the Mac."),
        ),
    ),
    (
        "Sleep and network",
        Setting::ResumeAfterStop,
        (
            "Start the runners again after a sleep or network stop",
            "Only on the network they stopped on.",
        ),
        (None, None),
    ),
];

/// the words on `platform`, with the Windows word where the macOS one is `None`.
fn words(platform: Platform, windows: Words, macos: MacWords) -> Words {
    match platform {
        Platform::Windows => windows,
        Platform::Macos => (macos.0.unwrap_or(windows.0), macos.1.unwrap_or(windows.1)),
    }
}

/// the label of the setting `key` names, as the window on `platform` shows it.
#[must_use]
pub fn label(key: &str, platform: Platform) -> Option<&'static str> {
    SETTINGS
        .into_iter()
        .find(|(_, setting, _, _)| setting.name() == key)
        .map(|(_, _, windows, macos)| words(platform, windows, macos).0)
}

impl LoginItemState {
    /// the state as "Login Items: <state>" names it.
    #[must_use]
    pub fn text(self) -> String {
        match self {
            Self::On => "On".to_string(),
            Self::WaitingForApproval => "Waiting for approval".to_string(),
            Self::Removed => "Removed from Open at Login".to_string(),
            Self::NotAdded { code } => format!("Could not be added (code {code})"),
            Self::NotRemoved { code } => format!("Could not be removed (code {code})"),
            Self::Off => "Off".to_string(),
        }
    }

    /// what the live region says when the state changes.
    #[must_use]
    pub fn announcement(self) -> String {
        format!("Login Items: {}.", self.text())
    }

    /// what the window says under the setting while the state differs from the setting,
    /// which is `on`.
    fn note(self, on: bool) -> Option<SettingNote> {
        let (text, tone) = match (on, self) {
            (true, Self::WaitingForApproval) => (
                format!(
                    "macOS needs your approval before Marshal opens at login. Allow Marshal in \
                     {LOGIN_ITEMS_PATH}."
                ),
                NoteTone::Warning,
            ),
            (true, Self::Removed) => (
                format!(
                    "Marshal was removed from Open at Login, so it does not open at login. To \
                     have it open at login again, add Marshal under Open at Login in \
                     {LOGIN_ITEMS_PATH}."
                ),
                NoteTone::Warning,
            ),
            (true, Self::NotAdded { .. }) => (
                "Marshal could not add itself to Open at Login. It tries again at the next \
                 launch or Start All, or when you change a setting."
                    .to_string(),
                NoteTone::Error,
            ),
            (false, Self::On | Self::WaitingForApproval) => (
                format!(
                    "Marshal is still in Open at Login, so it opens at login. To stop that, turn \
                     Marshal off under Open at Login in {LOGIN_ITEMS_PATH}."
                ),
                NoteTone::Warning,
            ),
            (false, Self::NotRemoved { .. }) => (
                format!(
                    "Marshal could not remove itself from Open at Login, so it still opens at \
                     login. It tries again at the next launch or Start All, or when you change \
                     a setting. To stop that now, turn Marshal off under Open at Login in \
                     {LOGIN_ITEMS_PATH}."
                ),
                NoteTone::Error,
            ),
            (true, Self::On | Self::NotRemoved { .. } | Self::Off)
            | (false, Self::Removed | Self::NotAdded { .. } | Self::Off) => return None,
        };
        Some(SettingNote { text, tone })
    }

    /// whether the tab needs attention: the setting is on, and the item waits for approval
    /// or was removed, which only you can settle in Login Items.
    fn needs_attention(self, on: bool) -> bool {
        on && matches!(self, Self::WaitingForApproval | Self::Removed)
    }
}

/// how a note is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum NoteTone {
    Info,
    Warning,
    Error,
}

/// what the window says under one setting.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SettingNote {
    pub text: String,
    pub tone: NoteTone,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SettingRow {
    /// the setting's key in `[lifecycle]`.
    pub key: String,
    pub label: String,
    pub description: String,
    /// "On (default).", "Off (default: on).", or why the value is not known.
    pub state: String,
    /// the checkbox's value, or `None` while it is not known.
    pub checked: Option<bool>,
    pub note: Option<SettingNote>,
    /// why the setting cannot be changed on this system; the checkbox stays focusable
    /// and does not toggle.
    pub fixed: Option<String>,
    /// on macOS, under the first setting, the state "Login Items: <state>" shows.
    pub login_item: Option<String>,
    /// [`OPEN_LOGIN_ITEMS`] while the login item differs from the setting.
    pub open_login_items: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SettingGroup {
    pub title: String,
    pub rows: Vec<SettingRow>,
}

/// one fact of the "Marshal" group, a term with its value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MarshalRow {
    pub term: String,
    pub value: String,
    /// whether the value is a path, which the page lets wrap only after a `\` or a `/`.
    pub path: bool,
    /// a line under the value, in the low tone.
    pub note: Option<String>,
    /// lines after the note, in the normal tone.
    pub after: Vec<String>,
    /// the button beside the value.
    pub button: Option<MessageLink>,
}

/// the "Marshal" group: facts about the app, in rows, and the button that opens the log
/// folder. It changes no setting, so it is the same whatever `unavailable` says.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MarshalGroup {
    pub title: String,
    pub rows: Vec<MarshalRow>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SettingsTab {
    pub intro: String,
    /// why no setting can be changed now; the page makes it every checkbox's
    /// description, and the checkboxes stay focusable and do not toggle.
    pub unavailable: Option<String>,
    /// whether the intro already says `unavailable`, so the page points the checkboxes
    /// at it and adds no paragraph of its own.
    pub reason_in_intro: bool,
    pub groups: Vec<SettingGroup>,
    /// the group after the settings; it never sets `chip`.
    pub marshal: MarshalGroup,
    /// [`NEEDS_ATTENTION`] while something on the tab needs the user.
    pub chip: Option<String>,
}

fn lifecycle<'a>(context: &Context<'a>) -> Option<&'a LifecycleInfo> {
    context
        .snapshot
        .and_then(|snapshot| snapshot.lifecycle.as_ref())
}

/// why the configuration file cannot be edited.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Unusable {
    Missing,
    /// unreadable or with problems.
    Invalid,
}

impl Unusable {
    fn words(self, step: NextStep) -> String {
        match self {
            Self::Missing => MISSING.to_string(),
            Self::Invalid => invalid(step),
        }
    }

    fn has_problems(self) -> bool {
        self != Self::Missing
    }
}

/// why no setting can be changed now, and whether the intro says it.
struct Reason {
    words: String,
    in_intro: bool,
}

impl Reason {
    fn elsewhere(words: &str) -> Self {
        Self {
            words: words.to_string(),
            in_intro: false,
        }
    }

    fn file(file: Unusable, step: NextStep) -> Self {
        Self {
            words: file.words(step),
            in_intro: file.has_problems(),
        }
    }
}

/// whether the configuration file cannot be edited: missing, unreadable or with problems.
fn file_unusable(context: &Context<'_>) -> Option<Unusable> {
    match &context.resident {
        Resident::Stopped(Stop::NoConfiguration) => return Some(Unusable::Missing),
        Resident::Stopped(Stop::InvalidConfiguration) => return Some(Unusable::Invalid),
        _ => {}
    }
    let status = context
        .snapshot
        .map_or("", |snapshot| snapshot.configuration.status.as_str());
    match status {
        "missing" => Some(Unusable::Missing),
        "invalid" | "unreadable" => Some(Unusable::Invalid),
        _ => None,
    }
}

fn unavailable(context: &Context<'_>, step: NextStep) -> Option<Reason> {
    match &context.resident {
        Resident::LostContact { .. } => {
            Some("Settings cannot be changed while Marshal's agent does not answer.")
        }
        Resident::Quitting => Some("Settings cannot be changed while Marshal is quitting."),
        Resident::Unknown(_) => Some(
            "Settings cannot be changed while this version of Marshal does not know what the agent is doing.",
        ),
        _ => None,
    }
    .map(Reason::elsewhere)
    .or_else(|| file_unusable(context).map(|file| Reason::file(file, step)))
    .or_else(|| {
        context
            .input
            .settings
            .and_then(|ui| ui.writing.as_ref())
            .map(|_| Reason::elsewhere("Settings cannot be changed while a setting is being saved."))
    })
    .or_else(|| {
        lifecycle(context)
            .is_none()
            .then_some(Reason::elsewhere("Settings cannot be changed: the agent did not report them."))
    })
}

fn on_off(on: bool) -> &'static str {
    if on { "On" } else { "Off" }
}

/// what the latest change of a setting says under it, as the live region says it too;
/// `step` is what the window names for reading the file.
fn result_note(result: &SettingResult, step: NextStep) -> Option<SettingNote> {
    let (text, tone) = match result {
        SettingResult::Saved { .. } => return None,
        SettingResult::Refused { code, .. } if code == "config_changed" => (
            format!(
                "Not saved: config.toml changed since Marshal read it. Your edits in the file \
                 were kept. {} to read them; then change the setting again.",
                capitalised(step.choose())
            ),
            NoteTone::Error,
        ),
        SettingResult::Refused { code, .. } if code == "busy" => (
            "Not saved: another change to config.toml was being applied. Change the setting again."
                .to_string(),
            NoteTone::Error,
        ),
        SettingResult::Refused { code, words } => {
            let words = plain(words);
            let next = match code.as_str() {
                "config_unwritable" => {
                    "Close any program that has config.toml open, then change the setting again."
                        .to_string()
                }
                "config_invalid" | "config_unusable" => {
                    format!("Fix config.toml, then {}.", step.choose())
                }
                // a form the agent does not edit, or a refusal this version does not know
                _ => format!(
                    "You can change the setting in config.toml instead, then {} to read it.",
                    step.choose()
                ),
            };
            (
                format!("Not saved: {}. {next}", words.trim_end_matches('.')),
                NoteTone::Error,
            )
        }
        SettingResult::LostContact => (
            "Not saved: Marshal has lost contact with the agent.".to_string(),
            NoteTone::Error,
        ),
        SettingResult::NotAnswered => (
            "The agent has not answered yet and may still save it. This shows the setting as \
             the agent last reported it."
                .to_string(),
            NoteTone::Info,
        ),
    };
    Some(SettingNote { text, tone })
}

impl SettingResult {
    /// what the live region says of the result; `label` is the setting's and `step` what
    /// the window names for reading the file, as [`crate::next_step`] has it.
    #[must_use]
    pub fn announcement(&self, label: &str, step: NextStep) -> String {
        match self {
            Self::Saved { on } => {
                format!("Saved: \"{label}\" is {}.", if *on { "on" } else { "off" })
            }
            other => result_note(other, step).map_or_else(String::new, |note| note.text),
        }
    }
}

/// what the agent's state says under `setting`, when anything.
fn state_note(
    context: &Context<'_>,
    lifecycle: Option<&LifecycleInfo>,
    setting: Setting,
) -> Option<SettingNote> {
    let lifecycle = lifecycle?;
    let note = |text: String, tone| Some(SettingNote { text, tone });
    match setting {
        // macOS's login item is the app's, and says its own note
        Setting::StartAtLogin if context.input.words.platform == Platform::Macos => None,
        Setting::StartAtLogin => match lifecycle.sign_in.as_deref() {
            Some("turned_off") => note(
                "Windows' Startup apps setting keeps Marshal from starting at sign-in. Turn \
                 Marshal on in Windows Settings\u{a0}>\u{a0}Apps\u{a0}>\u{a0}Startup."
                    .to_string(),
                NoteTone::Warning,
            ),
            Some("failed") => note(
                format!(
                    "Marshal could not register itself to start at sign-in ({}). It tries again \
                     at the next launch, at Start All, or when a change to config.toml is \
                     applied.",
                    plain(
                        lifecycle
                            .sign_in_error
                            .as_deref()
                            .unwrap_or("no reason given")
                    )
                ),
                NoteTone::Error,
            ),
            _ => None,
        },
        Setting::KeepAwake => lifecycle.keep_awake_warning.as_deref().and_then(|warning| {
            note(
                format!("{}.", capitalised(plain(warning).trim_end_matches('.'))),
                NoteTone::Warning,
            )
        }),
        Setting::ResumeAfterStop => {
            if matches!(
                &context.resident,
                Resident::Stopped(Stop::Signal(code)) if code == StopReason::RESUMED_TOO_OFTEN
            ) {
                return note(
                    "Not resumed: the runners stopped and started again too often within an \
                     hour. Choose Start All to run them again."
                        .to_string(),
                    NoteTone::Warning,
                );
            }
            match lifecycle.resume.as_deref() {
                Some(RESUME_WAITING) => note(
                    "Waiting for the network the runners stopped on.".to_string(),
                    NoteTone::Info,
                ),
                Some(RESUME_NO_GATEWAY) => note(
                    "Not resuming: the network the runners stopped on has no gateway hardware \
                     address to recognise it by."
                        .to_string(),
                    NoteTone::Info,
                ),
                _ => None,
            }
        }
        Setting::StartRunnersOnLaunch | Setting::StopOnNetworkChange => None,
    }
}

/// whether the configuration's problems name `setting` by exactly its key path, so its
/// value cannot be read.
fn unreadable(context: &Context<'_>, setting: Setting) -> bool {
    let named = format!("lifecycle.{}", setting.name());
    context.snapshot.is_some_and(|snapshot| {
        snapshot
            .configuration
            .problems
            .iter()
            .any(|text| problem(text).path.as_deref() == Some(named.as_str()))
    })
}

fn row(
    context: &Context<'_>,
    lifecycle: Option<&LifecycleInfo>,
    step: NextStep,
    (setting, label, description): (Setting, &str, &str),
) -> (SettingRow, bool) {
    let key = setting.name();
    let value = lifecycle
        .filter(|_| !unreadable(context, setting))
        .and_then(|lifecycle| lifecycle.settings.get(key));
    let saving = context
        .input
        .settings
        .and_then(|ui| ui.writing.as_ref())
        .filter(|(writing, _)| writing == key)
        .map(|(_, on)| *on);
    let latest = context.input.settings.and_then(|ui| ui.results.get(key));
    // a saved value holds the checkbox, and its state, until the snapshot shows it
    let saved = match latest {
        Some(SettingResult::Saved { on }) => Some(*on),
        _ => None,
    };
    let macos = context.input.words.platform == Platform::Macos;
    let fixed = macos && setting == Setting::StopOnNetworkChange;
    // macOS always stops the runners, whatever the file says, so the fixed row is on
    let on = saved.or(value.map(|value| value.on)).map(|on| on || fixed);
    let state = match (saving, on) {
        // the checkbox keeps the value chosen until the agent answers
        (Some(saving), _) => format!("Being saved as {}.", on_off(saving).to_lowercase()),
        (None, Some(on)) if on == setting.default_value() => {
            format!("{} (default).", on_off(on))
        }
        (None, Some(on)) => format!(
            "{} (default: {}).",
            on_off(on),
            on_off(setting.default_value()).to_lowercase()
        ),
        (None, None) if lifecycle.is_some() => "Not readable in config.toml.".to_string(),
        (None, None) => "Not known while config.toml cannot be read.".to_string(),
    };
    let result = latest.and_then(|result| result_note(result, step));
    let refused = result
        .as_ref()
        .is_some_and(|note| note.tone == NoteTone::Error);
    let login_item = context
        .input
        .login_item
        .filter(|_| macos && setting == Setting::StartAtLogin);
    // the login item differs from the setting: waiting, removed or not added while it is
    // on, still there or not removed while it is off
    let login_note = login_item.zip(on).and_then(|(state, on)| state.note(on));
    let login_attention = login_item
        .zip(on)
        .is_some_and(|(state, on)| state.needs_attention(on));
    let startup_off = !macos
        && lifecycle.and_then(|l| l.sign_in.as_deref()) == Some("turned_off")
        && setting == Setting::StartAtLogin;
    let row = SettingRow {
        key: key.to_string(),
        label: label.to_string(),
        description: description.to_string(),
        state,
        checked: saving.or(on),
        open_login_items: login_note.as_ref().map(|_| OPEN_LOGIN_ITEMS.to_string()),
        note: result
            .or(login_note)
            .or_else(|| state_note(context, lifecycle, setting)),
        fixed: fixed.then(|| NETWORK_FIXED_ON_MACOS.to_string()),
        login_item: login_item.map(LoginItemState::text),
    };
    (row, refused || startup_off || login_attention)
}

fn marshal_group(context: &Context<'_>) -> MarshalGroup {
    let input = context.input;
    let words = &input.words;
    // the agent's own word, when it gave one and it is not the app's
    let agent = context
        .snapshot
        .map(|snapshot| snapshot.agent.version.as_str())
        .filter(|version| !version.is_empty() && *version != input.app_version)
        .map(|version| format!("The agent runs version {}.", plain(version)));
    let row = |term: &str, value: &str, path: bool| MarshalRow {
        term: term.to_string(),
        value: value.to_string(),
        path,
        note: None,
        after: Vec::new(),
        button: None,
    };
    MarshalGroup {
        title: "Marshal".to_string(),
        rows: vec![
            MarshalRow {
                note: agent,
                ..row("Version", input.app_version, false)
            },
            update_row::row(context),
            MarshalRow {
                note: words.notices_note.map(str::to_string),
                ..row(
                    "Licence notices",
                    input.notices_path.unwrap_or(words.notices),
                    true,
                )
            },
            MarshalRow {
                button: Some(MessageLink::log_folder()),
                ..row("Logs", words.log_folder, true)
            },
        ],
    }
}

pub fn tab(context: &Context<'_>) -> SettingsTab {
    let lifecycle = lifecycle(context);
    let step = NextStep::of(context);
    let unavailable = unavailable(context, step);
    let invalid = file_unusable(context).filter(|file| file.has_problems());
    let mut attention = invalid.is_some();
    let mut groups: Vec<SettingGroup> = Vec::new();
    for (group, setting, windows, macos) in SETTINGS {
        let (label, description) = words(context.input.words.platform, windows, macos);
        let (row, needs) = row(context, lifecycle, step, (setting, label, description));
        attention |= needs;
        match groups.last_mut().filter(|last| last.title == group) {
            Some(last) => last.rows.push(row),
            None => groups.push(SettingGroup {
                title: group.to_string(),
                rows: vec![row],
            }),
        }
    }
    SettingsTab {
        intro: invalid.map_or_else(|| intro(step), |file| file.words(step)),
        reason_in_intro: unavailable.as_ref().is_some_and(|reason| reason.in_intro),
        unavailable: unavailable.map(|reason| reason.words),
        groups,
        marshal: marshal_group(context),
        chip: attention.then(|| NEEDS_ATTENTION.to_string()),
    }
}
