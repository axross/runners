//! what the window, the menu and the notification-area icon show for an agent
//! snapshot; it depends on no operating system, so its tests run everywhere.
//!
//! [`build`] turns an [`Input`], the agent's latest snapshot with the app's own state,
//! into a [`View`]. [`Tracker`] keeps what changes with time: the settled count of
//! runners up, the settled listeners and what the live region has said.

mod announce;
mod banner;
mod clock;
mod configuration;
mod confirm;
mod control;
mod diagnostics;
mod editor;
mod footer;
mod github;
mod host;
mod icon;
mod image_items;
mod images;
mod input;
mod listener_items;
mod menu;
mod next_step;
mod pools;
mod region;
mod settings;
mod settled;
mod state;
mod summary;
mod text;
mod tokens;
mod tracker;
mod update_items;
mod update_row;
mod view;

pub use announce::{Announced, Announcer, SUMMARY_INTERVAL_MS};
pub use banner::{Banner, BannerKind, Tone};
pub use clock::{Clock, elapsed};
pub use control::{Action, Confirmation, Control, Look};
pub use diagnostics::{DiagnosticItem, Diagnostics};
pub use editor::{EditorAccess, EditorField, editor_access};
pub use footer::Footer;
pub use github::{GithubNote, HIDDEN_NAMES, OpenRun, job_page};
pub use host::{HOST, HostWords, MACOS, Platform, WINDOWS};
pub use icon::{GlyphColour, IconState, Rgb, TaskbarMode};
pub use images::{ImageBlock, ImageCard, ImageLeftovers, ImageRow, ImageState, ImageTone};
pub use input::{
    Cause, Connection, GithubFeed, Input, LoginItemState, NotSaved, Pending, PendingKind,
    SettingResult, SettingsUi, TokenResult, TokenUi,
};
pub use menu::{Menu, MenuItem};
pub use next_step::{NextStep, next_step};
pub use pools::{Mark, PoolCard, PoolLabels, RunnerRow};
pub use region::Region;
pub use settings::{
    MarshalGroup, MarshalRow, NEEDS_ATTENTION, NoteTone, OPEN_LOGIN_ITEMS, SettingGroup,
    SettingNote, SettingRow, SettingsTab, label as setting_label,
};
pub use settled::{FALL_DELAY_MS, Settled};
pub use summary::Summary;
pub use text::plain;
pub use tokens::{
    TokenForm, TokenRow, TokenState, TokensTab, discarded_announcement, pools_started_by,
};
pub use tracker::{Tracker, Update};
pub use update_row::{
    CheckFailureReason, FailedUpdate, UpdateFailureReason, UpdateOutcome, UpdateState,
};
pub use view::{
    Attention, Body, Destination, FullWindow, Header, ListWindow, MessageLink, Tab, View, Window,
    build, icon_state, tooltip,
};
