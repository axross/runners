//! Exercise the real foreground event loop with Pre's display-free Linux windows.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use std::path::PathBuf;
use std::sync::{Arc, mpsc};
use std::time::Duration;

use gpui_kit::{App, QuitMode};
use marshal_cli::{agent::Launch, instance::roots::Roots};
use marshal_session::{
    Library, Log, NoUpdates, OwnExecutable, Present, Seams, Session, Shown, WallClock,
};
use marshal_view::{Clock, Connection, Input, build};

use super::{Resident, attach, bridge, open};

struct Silent;
impl Log for Silent {
    fn info(&self, _: &str) {}
    fn warn(&self, _: &str) {}
}

#[test]
fn a_closed_window_reopens_on_the_latest_view() {
    let (done, finished) = mpsc::channel();
    let foreground = std::thread::spawn(move || {
        gpui_kit::platform::headless()
            .with_quit_mode(QuitMode::Explicit)
            .run(exercise);
        done.send(()).unwrap();
    });
    finished.recv_timeout(Duration::from_secs(15)).unwrap();
    foreground.join().unwrap();
}

fn exercise(cx: &mut App) {
    gpui_kit::init(cx);
    let (bridge, inbox) = bridge::channel();
    // The session is never run. Reads resolve as disconnected while the test
    // delivers the same messages a live session would send to its presenter.
    let (_, handle) = Session::new(Seams {
        dial: Library::new(Roots::for_tests(&std::env::temp_dir()), "test"),
        launcher: Arc::new(OwnExecutable::at(PathBuf::new(), Arc::new(Silent))),
        present: bridge.clone(),
        log: Arc::new(Silent),
        time: Arc::new(WallClock::new(|| 0)),
        version: "test".into(),
        agent_version: "test".into(),
        launch: Launch::Stopped,
        fresh: false,
        updater: None,
        processes: Arc::new(NoUpdates),
        record: Arc::new(NoUpdates),
        words: marshal_view::HOST,
        login_item: None,
    });
    attach(handle, bridge.clone(), inbox, false, cx).unwrap();
    let screen = cx.global::<Resident>().screen.clone();
    let first = screen.read(cx).main.unwrap();
    cx.spawn(async move |cx| {
        first
            .update(cx, |_, window, _| window.remove_window())
            .unwrap();
        cx.update(|cx| assert!(screen.read(cx).main.is_none()));
        let expected = build(&Input::new(
            Connection::StartingMarshal,
            None,
            Clock::new(0, 0),
        ));
        bridge.present(&Shown {
            revision: 2,
            view: expected.clone(),
            announce: vec!["while closed".into()],
        });
        // Wait for the foreground mailbox to deliver the snapshot independently
        // of any window. The outer test bounds the complete event loop.
        while !cx.update(|cx| screen.read(cx).view.is_some()) {
            cx.background_executor()
                .timer(Duration::from_millis(10))
                .await;
        }
        cx.update(|cx| {
            open(&screen, cx).unwrap();
            let state = screen.read(cx);
            assert_eq!(state.view.as_deref(), Some(&expected));
            assert_ne!(state.main.unwrap(), first);
            assert!(state.announcements.is_empty());
            assert!(state.announced.is_empty());
        });
        bridge.send(bridge::Effect::Shutdown);
    })
    .detach();
}
