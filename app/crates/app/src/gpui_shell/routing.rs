use gpui_kit::base::input::{Input, InputAccessibility, InputState};
use gpui_kit::base::{Dialog, DialogBackdrop, DialogPopup};
use gpui_kit::prelude::*;
use gpui_kit::{App, Context, Div, Entity, FocusHandle, Role, Window, div};
use marshal_cli::agent::config::ConfigChange;
use marshal_session::{ConfigAnswer, ConfigRequest, Failure};
use marshal_view::EditorAccess;
use serde_json::json;

use super::{Screen, button, panel};

#[derive(Default)]
pub(super) struct Routing {
    // The file revision belongs to the read, even when a check returns a new revision.
    source: Option<(String, String)>,
    draft: String,
    input: Option<Entity<InputState>>,
    review: Option<ConfigChange>,
    opener: Option<FocusHandle>,
    cancel: Option<FocusHandle>,
    busy: bool,
    needs_read: bool,
    generation: u64,
    message: String,
}

impl Routing {
    #[cfg(all(test, debug_assertions, target_os = "linux"))]
    pub(super) fn input(&self) -> Option<&Entity<InputState>> {
        self.input.as_ref()
    }

    pub(super) fn hidden(&mut self, cx: &App) {
        self.keep_input(cx);
        self.invalidate_review();
        self.opener = None;
    }

    pub(super) fn availability(&mut self, access: Option<&EditorAccess>) {
        if access.is_none_or(|access| {
            access.reason.is_some()
                || self
                    .review
                    .as_ref()
                    .is_some_and(|change| change.applies == access.stopped)
        }) {
            self.invalidate_review();
        }
    }

    fn keep_input(&mut self, cx: &App) {
        if let Some(input) = self.input.take() {
            self.draft = input.read(cx).value().to_string();
        }
    }

    fn invalidate_review(&mut self) {
        self.generation = self.generation.wrapping_add(1);
        self.review = None;
        self.cancel = None;
    }

    fn request(&self, check: bool) -> Option<ConfigRequest> {
        let (revision, original) = self.source.as_ref()?;
        if self.draft == *original || self.needs_read {
            return None;
        }
        let edit = if self.draft.is_empty() {
            json!({"op": "remove", "path": "routing_label"})
        } else {
            json!({"op": "set", "path": "routing_label", "value": self.draft})
        };
        Some(ConfigRequest::Edit {
            revision: revision.clone(),
            edits: json!([edit]),
            check,
        })
    }

    pub(super) fn read(&mut self, answer: ConfigAnswer) -> Result<(), String> {
        let ConfigAnswer::Read(file) = answer else {
            return Err("Unexpected configuration response.".into());
        };
        if file.too_large || !matches!(file.status.as_str(), "valid" | "invalid") {
            return Err("The agent cannot provide editable configuration values.".into());
        }
        let label = file
            .settings
            .get("routing_label")
            .and_then(|v| v.as_str())
            .unwrap_or("");
        if self
            .source
            .as_ref()
            .is_none_or(|(_, original)| self.draft == *original)
        {
            self.draft = label.to_owned();
        }
        self.source = Some((file.revision, label.to_owned()));
        self.needs_read = false;
        Ok(())
    }

    fn failure(&mut self, failure: &Failure) {
        self.message = failure.words();
        if matches!(failure, Failure::Lost | Failure::TimedOut)
            || matches!(failure, Failure::Config { code, .. } if code == "config_changed")
        {
            self.needs_read = true;
            self.message
                .push_str(" Read the current configuration and review again.");
        }
    }
}

fn access(screen: &Screen) -> Option<&EditorAccess> {
    screen.view.as_ref()?.window.editor.as_ref()
}

fn read_file(screen: &mut Screen, cx: &mut Context<Screen>) {
    if screen.routing.busy || access(screen).is_none_or(|a| a.read_reason.is_some()) {
        return;
    }
    screen.routing.keep_input(cx);
    screen.routing.busy = true;
    screen.routing.message = "Reading configuration…".into();
    cx.notify();
    let handle = screen.handle.clone();
    cx.spawn(async move |weak, cx| {
        let answer = handle.config(ConfigRequest::Read).await;
        let _ = weak.update(cx, |screen, cx| {
            let editor = &mut screen.routing;
            editor.busy = false;
            editor.message = match answer {
                Ok(answer) => editor.read(answer).err().unwrap_or_default(),
                Err(error) => error.words(),
            };
            cx.notify();
        });
    })
    .detach();
}

fn checked(screen: &Screen, change: &ConfigChange, generation: u64) -> bool {
    screen.routing.generation == generation
        && access(screen).is_some_and(|a| a.reason.is_none() && a.stopped != change.applies)
}

fn review(screen: &mut Screen, apply: bool, cx: &mut Context<Screen>) {
    if screen.routing.busy || access(screen).is_none_or(|a| a.reason.is_some()) {
        return;
    }
    screen.routing.keep_input(cx);
    let Some(request) = screen.routing.request(true) else {
        screen.routing.message = "Change the routing label before reviewing.".into();
        cx.notify();
        return;
    };
    let editor = &mut screen.routing;
    let approved = editor.review.take();
    if apply && approved.is_none() {
        return;
    }
    let generation = editor.generation;
    let handle = screen.handle.clone();
    editor.cancel = None;
    editor.busy = true;
    editor.message = "Checking configuration changes…".into();
    cx.notify();
    cx.spawn(async move |weak, cx| {
        let answer = handle.config(request).await;
        let write = weak.update(cx, |screen, cx| {
            cx.notify();
            screen.routing.busy = false;
            match answer {
                Ok(ConfigAnswer::Change(change)) if checked(screen, &change, generation) => {
                    let editor = &mut screen.routing;
                    if apply && approved.as_ref() == Some(&change) {
                        editor.busy = true;
                        editor.message = "Applying configuration…".into();
                        return editor.request(false);
                    }
                    editor.review = Some(change);
                    editor.message = if apply {
                        "The effects changed. Review them again.".into()
                    } else {
                        String::new()
                    };
                }
                Err(failure) => screen.routing.failure(&failure),
                _ => screen.routing.message = "Review again. Marshal's state changed.".into(),
            }
            None
        });
        if let Ok(Some(request)) = write {
            let result = handle.config(request).await;
            let _ = weak.update(cx, |screen, cx| {
                let editor = &mut screen.routing;
                editor.busy = false;
                match result {
                    Ok(ConfigAnswer::Change(_)) => {
                        editor.source = None;
                        editor.draft.clear();
                        editor.message = "Routing label saved.".into();
                    }
                    Err(failure) => editor.failure(&failure),
                    _ => editor.message = "Unexpected configuration response.".into(),
                }
                cx.notify();
            });
        }
    })
    .detach();
}

fn dismiss(screen: &mut Screen, window: &mut Window, cx: &mut Context<Screen>) {
    screen.routing.invalidate_review();
    if let Some(focus) = &screen.routing.opener {
        focus.focus(window, cx);
    }
    cx.notify();
}

fn confirmation(
    screen: &mut Screen,
    window: &mut Window,
    cx: &mut Context<Screen>,
) -> Option<Dialog> {
    let editor = &mut screen.routing;
    let change = editor.review.as_ref()?;
    let cancel = editor.cancel.get_or_insert_with(|| {
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        focus
    });
    let (_, colors) = panel(window);
    let mut popup = DialogPopup::new()
        .flex()
        .flex_col()
        .gap_2()
        .p_4()
        .bg(colors.background)
        .child("Apply routing label change?")
        .child(format!("Routing label: {}", editor.draft))
        .child(if change.applies {
            "Applies now."
        } else {
            "Takes effect at the next Start All."
        });
    for effect in &change.effects {
        let warning = if effect.stops_runners {
            " Running jobs may fail."
        } else {
            ""
        };
        popup = popup.child(format!(
            "{}: {} ({} → {} runners).{}",
            marshal_view::plain(&effect.pool),
            marshal_view::plain(&effect.change),
            effect.runners_before,
            effect.runners_after,
            warning
        ));
    }
    let cancel = cancel.clone();
    let apply = window
        .use_keyed_state("routing-apply-focus", cx, |_, cx| cx.focus_handle())
        .read(cx)
        .clone();
    let weak = cx.weak_entity();
    let popup = popup
        .child(
            button("cancel-routing", "Cancel".into(), &colors)
                .track_focus(&cancel)
                .on_click(cx.listener(|screen, _, window, cx| dismiss(screen, window, cx))),
        )
        .child(
            button("apply-routing", "Apply".into(), &colors)
                .track_focus(&apply)
                .on_click(cx.listener(|screen, _, _, cx| review(screen, true, cx))),
        );
    Some(
        Dialog::new(cx)
            .accessibility_label("Apply routing label change?")
            .backdrop(DialogBackdrop::new().size_full())
            .popup(popup)
            .on_ok(move |_, window, cx| {
                if apply.is_focused(window) {
                    let _ = weak.update(cx, |screen, cx| review(screen, true, cx));
                }
                cancel.is_focused(window)
            })
            .on_close(cx.listener(|screen, _, window, cx| dismiss(screen, window, cx))),
    )
}

pub(super) fn controls(screen: &mut Screen, window: &mut Window, cx: &mut Context<Screen>) -> Div {
    let Some(access) = access(screen) else {
        return div();
    };
    let reason = access.reason.clone();
    let read_reason = access.read_reason.clone();
    let (_, colors) = panel(window);
    let mut controls = div()
        .flex()
        .flex_col()
        .gap_2()
        .children(confirmation(screen, window, cx));
    let editor = &mut screen.routing;
    if !editor.message.is_empty() {
        controls = controls.child(
            div()
                .id("routing-status")
                .role(Role::Status)
                .child(editor.message.clone()),
        );
    }
    if editor.busy || editor.review.is_some() {
        return controls;
    }
    if editor.source.is_none() || editor.needs_read {
        if let Some(reason) = read_reason {
            return controls.child(super::token::unavailable(
                "read-routing",
                "Read routing label",
                &reason,
                &colors,
                window,
                cx,
            ));
        }
        return controls.child(
            button("read-routing", "Read routing label".into(), &colors)
                .on_click(cx.listener(|screen, _, _, cx| read_file(screen, cx))),
        );
    }
    let input = editor.input.get_or_insert_with(|| {
        cx.new(|cx| {
            let mut state = InputState::new(window, cx).default_value(editor.draft.clone());
            state.set_accessibility(
                InputAccessibility::new(Some(Role::TextInput))
                    .with_label(Some("Routing label".into())),
            );
            state
        })
    });
    controls = controls.child("Routing label").child(
        div()
            .w_full()
            .border_1()
            .border_color(colors.border)
            .child(Input::new(input)),
    );
    if let Some(reason) = reason {
        return controls.child(super::token::unavailable(
            "review-routing",
            "Review routing label",
            &reason,
            &colors,
            window,
            cx,
        ));
    }
    let opener = editor.opener.get_or_insert_with(|| cx.focus_handle());
    controls.child(
        button("review-routing", "Review routing label".into(), &colors)
            .track_focus(opener)
            .on_click(cx.listener(|screen, _, _, cx| review(screen, false, cx))),
    )
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    fn read(revision: &str, label: &str) -> ConfigAnswer {
        ConfigAnswer::Read(
            serde_json::from_value(json!({
                "revision": revision, "status": "valid", "settings": {"routing_label": label}
            }))
            .unwrap(),
        )
    }

    #[test]
    fn a_changed_file_requires_a_new_read_and_keeps_the_draft() {
        let mut routing = Routing::default();
        routing.read(read("original", "old")).unwrap();
        assert!(routing.request(true).is_none());
        routing.draft = "draft".into();
        routing.failure(&Failure::Config {
            code: "config_changed".into(),
            message: "File changed.".into(),
            problems: vec![],
        });
        assert!(routing.request(false).is_none());
        routing.read(read("fresh", "other")).unwrap();
        for check in [true, false] {
            assert_eq!(
                routing.request(check),
                Some(ConfigRequest::Edit {
                    revision: "fresh".into(),
                    edits: json!([{"op": "set", "path": "routing_label", "value": "draft"}]),
                    check,
                })
            );
        }
    }
}
