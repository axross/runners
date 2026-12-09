//! the app's session with its agent, kept free of the web view so it builds and is
//! tested everywhere: the connection lifecycle, the view it keeps current, the token
//! path, the launcher that starts the agent from the app's own executable, the app's
//! log, its part in an update: the feed check, the drain, and the record kept across an
//! update, and on macOS the login item kept in step with `start_at_login`.

mod choose;
mod connect;
mod launcher;
mod library;
mod location;
mod log;
mod login_item;
mod marker;
mod record;
mod seam;
mod session;
mod update_status;
mod wall;

pub use choose::{Chosen, Confirmable, Then, choose};
pub use connect::RETRY_EVERY;
pub use launcher::{Children, OwnExecutable};
pub use library::{Agent, Library, dial_error, failure};
pub use location::{
    ANY_LOCATION_VARIABLE, bundle_of, in_applications, may_control_agent, notices_path,
};
pub use log::{AppLog, KEPT_FILES, MAX_FILE_BYTES};
pub use login_item::{LOGIN_ITEM_RECORD_FILE, LoginItem};
pub use marker::MarkerFile;
pub use record::{MOVED_FILE, RECORD_APPLIES_FOR, RECORD_FILE, RecordFile};
pub use seam::{
    AgentInfo, CheckFailureReason, Checked, ConfigAnswer, ConfigRequest, Connected, Dial,
    DialError, Failure, InstallError, Later, Launcher, Link, Log, LoginItemError, LoginItemRecord,
    LoginItemService, LoginStatus, Method, NoUpdates, Present, Process, Processes, Pushed, Record,
    Shown, TimeSource, Updater, Verified,
};
pub use session::{
    Act, CHECK_EVERY, EXIT_WITHIN, Ended, Forms, GITHUB_ASK_AGAIN, Handle, RENEW_EVERY, Seams,
    Session,
};
pub use update_status::{FailedUpdate, UpdateFailureReason, UpdateOutcome, UpdateStatus};
pub use wall::WallClock;
