//! the words that name the operating system Marshal runs on and what runs its jobs:
//! where tokens are kept, where the agent's logs and its default configuration are,
//! where the icon lives, how a stuck process is ended, which
//! document says how to recover, what a runner runs in and what Build makes. The view
//! takes them from its input, which has W1's Windows words unless the app gives the
//! host's, so every view can be drawn and tested in either set on any operating system.

/// the system the window is drawn on, where its settings differ as well as its words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Platform {
    Windows,
    Macos,
}

/// one operating system's words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HostWords {
    /// the system these words name, so a view never draws one system's words with the
    /// other's settings.
    pub platform: Platform,
    /// the store that keeps tokens.
    pub store: &'static str,
    /// where the agent's logs are.
    pub log_folder: &'static str,
    /// where the configuration is when the agent does not say.
    pub default_configuration: &'static str,
    /// where the licence notices are: the installer's own path on Windows, and on the
    /// Mac the one in Applications, which the app replaces with its own bundle's.
    pub notices: &'static str,
    /// how to read the notices where the path alone does not get there.
    pub notices_note: Option<&'static str>,
    /// the main window's footer note on closing it.
    pub close_note: &'static str,
    /// why another Marshal may hold the lock, and how to find it.
    pub lock_held: &'static str,
    /// how to end an agent that does not answer.
    pub end_stuck_agent: &'static str,
    /// the document with the manual recovery and the token permissions.
    pub host_document: &'static str,
    /// what Build makes and the runners run on: "runner image" or "golden VM".
    pub image: &'static str,
    /// the same, where W1's words say only "image".
    pub image_short: &'static str,
    /// what one runner runs in, and more than one.
    pub workload: &'static str,
    pub workloads: &'static str,
    /// the program that builds the image and whose output goes to the log.
    pub engine: &'static str,
    /// a pool that waits for that program, and what to do about it.
    pub waiting: &'static str,
    pub start_engine: &'static str,
    /// the menu's items, in order: Open Marshal, Start all, Stop all, Build and Quit, in
    /// sentence case on Windows and title case on the Mac, as each system's menus are.
    pub menu: [&'static str; 5],
}

pub const WINDOWS: HostWords = HostWords {
    platform: Platform::Windows,
    store: "Windows Credential Manager",
    log_folder: "%LOCALAPPDATA%\\marshal\\logs\\",
    default_configuration: "%LOCALAPPDATA%\\marshal\\config.toml",
    notices: "%LOCALAPPDATA%\\Programs\\marshal\\THIRD-PARTY-NOTICES.txt",
    notices_note: None,
    close_note: "Closing this window keeps Marshal running in the notification area.",
    lock_held: "Another Marshal process holds the runner lock, and Marshal cannot tell which: one that is starting or ending, an older version, or another Windows user's. Marshal checks again every 5 s. If it stays, look in Task Manager for marshal.exe or marshal-app.exe, or sign the other user out.",
    end_stuck_agent: "End marshal-app.exe in Task Manager, then open Marshal again; the next start removes the containers it left.",
    host_document: "Windows Runner Host",
    image: "runner image",
    image_short: "image",
    workload: "container",
    workloads: "containers",
    engine: "Docker",
    waiting: "Waiting for Docker",
    start_engine: "Start Docker Desktop. Marshal checks every 5 s.",
    menu: [
        "Open Marshal",
        "Start all runners",
        "Stop all runners",
        "Build image",
        "Quit Marshal",
    ],
};

pub const MACOS: HostWords = HostWords {
    platform: Platform::Macos,
    store: "the login keychain",
    log_folder: "~/Library/Logs/marshal/",
    default_configuration: "~/Library/Application Support/marshal/config.toml",
    notices: "/Applications/Marshal.app/Contents/Resources/THIRD-PARTY-NOTICES.txt",
    notices_note: Some("In Finder, Control-click Marshal and choose Show Package Contents."),
    close_note: "Closing this window keeps Marshal running in the menu bar.",
    lock_held: "Another Marshal process holds the runner lock, and Marshal cannot tell which: one that is starting or ending, an older version such as the marshal command, or another user's. Marshal checks again every 5 s. If it stays, look in Activity Monitor for marshal or Marshal, or log the other user out.",
    end_stuck_agent: "Force quit Marshal's agent in Activity Monitor, then open Marshal again; the next start deletes the VMs it left.",
    host_document: "macOS Runner Host",
    image: "golden VM",
    image_short: "golden VM",
    workload: "VM",
    workloads: "VMs",
    engine: "Tart",
    waiting: "Waiting for Tart",
    start_engine: "Install Tart and Softnet, and set Softnet's SUID bit, as macOS Runner Host says. Marshal checks every 5 s.",
    menu: [
        "Open Marshal",
        "Start All Runners",
        "Stop All Runners",
        "Build Image",
        "Quit Marshal",
    ],
};

/// the words of the operating system this build is for, which the app gives the view.
pub const HOST: HostWords = if cfg!(target_os = "macos") {
    MACOS
} else {
    WINDOWS
};

#[cfg(test)]
mod tests {
    use super::{HOST, MACOS, Platform, WINDOWS};

    #[test]
    fn each_set_of_words_names_its_own_platform() {
        assert_eq!(WINDOWS.platform, Platform::Windows);
        assert_eq!(MACOS.platform, Platform::Macos);
    }

    #[test]
    fn the_hosts_words_are_this_targets() {
        let expected = if cfg!(target_os = "macos") {
            MACOS
        } else {
            WINDOWS
        };
        assert_eq!(HOST, expected);
    }

    #[test]
    fn the_macs_words_name_nothing_of_windows_or_docker() {
        let all = [
            MACOS.store,
            MACOS.log_folder,
            MACOS.default_configuration,
            MACOS.notices,
            MACOS.notices_note.unwrap_or_default(),
            MACOS.close_note,
            MACOS.lock_held,
            MACOS.end_stuck_agent,
            MACOS.host_document,
            MACOS.image,
            MACOS.image_short,
            MACOS.workload,
            MACOS.workloads,
            MACOS.engine,
            MACOS.waiting,
            MACOS.start_engine,
        ];
        for text in all {
            for windows in [
                "Windows",
                "Credential Manager",
                "Task Manager",
                ".exe",
                "notification area",
                "container",
                "Docker",
                "image",
                "%LOCALAPPDATA%",
                "\\",
            ] {
                assert!(!text.contains(windows), "{text:?} names {windows:?}");
            }
        }
    }
}
