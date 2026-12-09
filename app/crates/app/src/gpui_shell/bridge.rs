use std::collections::VecDeque;
use std::sync::{Arc, Mutex, PoisonError, Weak};

use marshal_session::{Present, Shown, Then};
use marshal_view::{Confirmation, View};
use tokio::sync::mpsc;

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Effect {
    Show,
    Menu(String),
    Announce(String),
    Question { question: Confirmation, then: Then },
    ClearSecrets,
    WindowShown,
    Shutdown,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Delivery {
    Snapshot(Box<View>),
    Effect(Effect),
}

#[derive(Default)]
struct Pending {
    newest: Option<u64>,
    snapshot: Option<Box<View>>,
    effects: VecDeque<Effect>,
    // a newer snapshot takes its place after every effect that arrived before it.
    effects_before_snapshot: usize,
}

impl Pending {
    fn next(&mut self) -> Option<Delivery> {
        if self.effects_before_snapshot == 0
            && let Some(snapshot) = self.snapshot.take()
        {
            return Some(Delivery::Snapshot(snapshot));
        }
        self.effects_before_snapshot = self.effects_before_snapshot.saturating_sub(1);
        self.effects.pop_front().map(Delivery::Effect)
    }
}

pub(super) struct Bridge {
    pending: Weak<Mutex<Pending>>,
    wake: mpsc::Sender<()>,
}

pub(super) struct Inbox {
    pending: Arc<Mutex<Pending>>,
    wake: mpsc::Receiver<()>,
}

pub(super) fn channel() -> (Arc<Bridge>, Inbox) {
    let pending = Arc::new(Mutex::new(Pending::default()));
    let (send, receive) = mpsc::channel(1);
    (
        Arc::new(Bridge {
            pending: Arc::downgrade(&pending),
            wake: send,
        }),
        Inbox {
            pending,
            wake: receive,
        },
    )
}

impl Present for Bridge {
    fn present(&self, shown: &Shown) {
        let Some(pending) = self.pending.upgrade() else {
            return;
        };
        let mut pending = pending.lock().unwrap_or_else(PoisonError::into_inner);
        if pending
            .newest
            .is_none_or(|revision| shown.revision > revision)
        {
            pending.newest = Some(shown.revision);
            pending.snapshot = Some(Box::new(shown.view.clone()));
            pending.effects_before_snapshot = pending.effects.len();
        }
        pending
            .effects
            .extend(shown.announce.iter().cloned().map(Effect::Announce));
        drop(pending);
        let _ = self.wake.try_send(());
    }
}

impl Bridge {
    pub(super) fn send(&self, effect: Effect) {
        let Some(pending) = self.pending.upgrade() else {
            return;
        };
        pending
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .effects
            .push_back(effect);
        let _ = self.wake.try_send(());
    }
}

impl Inbox {
    pub(super) async fn recv(&mut self) -> Option<Delivery> {
        loop {
            if let Some(delivery) = self
                .pending
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .next()
            {
                return Some(delivery);
            }
            self.wake.recv().await?;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use marshal_view::{Clock, Connection, Input};

    fn shown(revision: u64, announcements: &[&str]) -> Shown {
        Shown {
            revision,
            announce: announcements
                .iter()
                .map(|message| (*message).to_owned())
                .collect(),
            view: marshal_view::build(&Input::new(
                Connection::StartingMarshal,
                None,
                Clock::new(0, 0),
            )),
        }
    }

    fn question(then: Then) -> Effect {
        Effect::Question {
            question: Confirmation {
                title: "Confirm action?".into(),
                body: "The action affects running jobs.".into(),
                confirm: "Confirm".into(),
                cancel: "Cancel".into(),
            },
            then,
        }
    }

    #[tokio::test]
    async fn interleaved_effects_survive_snapshot_coalescing_without_a_window() {
        let (bridge, mut inbox) = channel();
        bridge.present(&shown(1, &["one", "two"]));
        bridge.send(question(Then::Quit));
        let mut latest = shown(3, &["three"]);
        latest.view.tooltip = "latest".into();
        bridge.present(&latest);
        bridge.send(Effect::ClearSecrets);
        bridge.send(question(Then::Act(marshal_session::Act::StopAll)));
        bridge.present(&shown(2, &["late announcement"]));
        bridge.send(Effect::WindowShown);
        bridge.send(Effect::Shutdown);
        drop(bridge);

        let mut received = Vec::new();
        while let Some(delivery) = inbox.recv().await {
            received.push(delivery);
        }
        assert_eq!(
            received,
            [
                Delivery::Effect(Effect::Announce("one".into())),
                Delivery::Effect(Effect::Announce("two".into())),
                Delivery::Effect(question(Then::Quit)),
                Delivery::Snapshot(Box::new(latest.view)),
                Delivery::Effect(Effect::Announce("three".into())),
                Delivery::Effect(Effect::ClearSecrets),
                Delivery::Effect(question(Then::Act(marshal_session::Act::StopAll))),
                Delivery::Effect(Effect::Announce("late announcement".into())),
                Delivery::Effect(Effect::WindowShown),
                Delivery::Effect(Effect::Shutdown),
            ]
        );
    }

    #[tokio::test]
    async fn a_delayed_read_cannot_replace_the_last_delivered_snapshot() {
        let (bridge, mut inbox) = channel();
        let new = shown(2, &[]);
        bridge.present(&new);
        assert_eq!(
            inbox.recv().await,
            Some(Delivery::Snapshot(Box::new(new.view)))
        );

        bridge.present(&shown(1, &[]));
        bridge.present(&shown(2, &["same revision"]));
        drop(bridge);
        assert_eq!(
            inbox.recv().await,
            Some(Delivery::Effect(Effect::Announce("same revision".into())))
        );
        assert_eq!(inbox.recv().await, None);
    }
}
